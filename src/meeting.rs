//! Meeting recorder (Labs, docs/sora/02-architecture-proposal.md ADR-0002).
//!
//! One click records the meeting app's own sound: Windows process loopback (build 20348 or later) captures the audio
//! of one process tree (Zoom, Teams, Webex and the others in PROVIDERS), so music or a game playing on the same PC
//! stays out. A browser tab cannot be told apart from the browser's other tabs this way: a meeting in Chrome or Edge is
//! offered only as "all of this browser's sound", and only after you say so. Sora never falls back to recording all
//! of the PC's sound by itself: that is a separate choice you make. The microphone is off unless you switch it on,
//! and goes to a file of its own.
//!
//! Recordings stream to disk (WAV, 48 kHz, 16-bit stereo) as `<name>.wav.part` and become `<name>.wav` when they stop;
//! a `.part` left by a crash is repaired and kept the next time the Meeting tab opens. A finished recording is then
//! compressed to Opus (32 kbit/s mono, about 14 MB an hour) with the bundled FFmpeg, and the WAV removed; if that fails
//! the WAV stays. Cloud meeting processing requires an enabled, verified service and audio opt-in.
#![cfg_attr(not(win), allow(dead_code, unused_imports))]
use std::{collections::{HashMap, HashSet}, fs::{File, OpenOptions}, io::{Seek, SeekFrom, Write}, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering}, mpsc, Arc, Mutex}, thread, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
// What differs per OS lives in win/meeting.rs and mac/meeting.rs (picked by cfg(win) from build.rs).
#[cfg(win)]
#[path = "win/meeting.rs"]
mod os;
#[cfg(not(win))]
#[path = "mac/meeting.rs"]
mod os;
#[allow(unused_imports)]
pub(crate) use os::*;
#[path = "meeting_tab.rs"]
mod tab;
#[path = "meeting_vault.rs"]
pub(crate) mod vault;
#[path = "meeting_store.rs"]
mod store;
pub(crate) use store::*;
#[path = "meeting_share.rs"]
mod share;
pub(crate) use share::*;
/// A tab recording waiting for the page to be given a tab: (cancel, browser name). Nothing is recorded yet.
static PENDING: Mutex<Option<(Arc<AtomicBool>, String)>> = Mutex::new(None);
/// Browsers whose tab picker gives the tab's sound.
const TAB_BROWSERS: [&str; 5] = ["chrome.exe", "msedge.exe", "brave.exe", "opera.exe", "vivaldi.exe"];

/// Process loopback needs this Windows build (Microsoft's ApplicationLoopback sample).
pub const LOOPBACK_BUILD: u32 = 20348;
const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const BITS: u16 = 16;
const BLOCK: u32 = (CHANNELS as u32) * (BITS as u32) / 8;

// ---------------------------------------------------------------- meeting apps
/// (exe, name, words in a window title that mean a call is on screen, is a browser)
const PROVIDERS: [(&str, &str, &[&str], bool); 15] = [
    ("zoom.exe", "Zoom", &["zoom meeting", "zoom webinar", "meeting controls"], false),
    ("ms-teams.exe", "Microsoft Teams", &["meeting", "call with", "| call", "huddle"], false),
    ("teams.exe", "Microsoft Teams", &["meeting", "call with", "| call"], false),
    ("webexhost.exe", "Webex", &["meeting", "webex"], false),
    ("ciscocollabhost.exe", "Webex", &["meeting"], false),
    ("slack.exe", "Slack", &["huddle"], false),
    ("lark.exe", "Lark", &["meeting", "video call"], false),
    ("feishu.exe", "Lark", &["meeting", "video call"], false),
    ("chrome.exe", "Chrome", &["meet.google.com", "google meet", "meet -", "| microsoft teams", "zoom meeting", "webex"], true),
    ("msedge.exe", "Edge", &["meet.google.com", "google meet", "meet -", "| microsoft teams", "zoom meeting", "webex"], true),
    ("firefox.exe", "Firefox", &["meet.google.com", "google meet", "meet -", "| microsoft teams", "zoom meeting", "webex"], true),
    ("brave.exe", "Brave", &["meet.google.com", "google meet", "meet -", "| microsoft teams", "zoom meeting"], true),
    ("opera.exe", "Opera", &["meet.google.com", "google meet", "meet -", "| microsoft teams"], true),
    ("vivaldi.exe", "Vivaldi", &["meet.google.com", "google meet", "meet -", "| microsoft teams"], true),
    // macOS only (mac/meeting.rs names it).
    ("safari.exe", "Safari", &["meet.google.com", "google meet", "meet -", "| microsoft teams", "zoom meeting", "webex"], true),
];

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Candidate {
    pub pid: u32, pub provider: String, pub title: String, pub exe: String,
    /// "high", "medium" or "low", from `score` (see `score`).
    pub confidence: String, pub score: u32, pub reasons: Vec<String>,
    /// True only for a desktop meeting app captured by its own process tree. A browser is never isolated per tab.
    pub isolated: bool, pub browser: bool,
}
/// What the scan saw for one app's process tree (pure input to `score`).
#[derive(Default, Clone, Debug)]
pub struct Signals { pub running: bool, pub call_window: Option<String>, pub any_window: Option<String>, pub audio_active: bool,
    /// `call_window` matched only a common word (`WEAK_WORDS`).
    pub weak: bool,
    /// It listens to the microphone now (macOS tells this; always false on Windows).
    pub mic: bool }
/// Words that also show up in titles outside a call ("Meeting notes", Webex's own window).
const WEAK_WORDS: [&str; 2] = ["meeting", "webex"];
/// The window title that suggests a call, and whether only a common word says so; a clear title wins (pure; tested).
fn call_title<'a>(titles: impl Iterator<Item=&'a String>, words: &[&str]) -> (Option<String>, bool) {
    let mut weak = None;
    for title in titles {
        let lower = title.to_lowercase();
        if words.iter().any(|w| !WEAK_WORDS.contains(w) && lower.contains(w)) { return (Some(title.clone()), false); }
        if weak.is_none() && words.iter().any(|w| lower.contains(w)) { weak = Some(title.clone()); }
    }
    let only_weak = weak.is_some();
    (weak, only_weak)
}
/// Which apps the page offers: a desktop app with a window or sound, so it can be chosen even when Sora sees no call;
/// a browser only with a meeting page open, or listening to the microphone (pure; tested).
fn listed(browser: bool, s: &Signals) -> bool { s.mic || if browser { s.call_window.is_some() } else { s.any_window.is_some() || s.audio_active } }
/// Weights: a known app running is weak (1), and so is a title with only a common word; a window that shows a call is
/// medium (2); the app playing sound right now
/// is medium (2), and so is listening to the microphone. Not listening says nothing: people stay muted for whole meetings.
/// Pure; tested.
pub fn score(s: &Signals) -> (u32, &'static str, Vec<String>) {
    let mut n = 0; let mut why = vec![];
    if s.running { n += 1; why.push("App is running".to_string()); }
    if let Some(t) = &s.call_window { n += if s.weak { 1 } else { 2 }; why.push(format!("{}: {}", if s.weak { "Window" } else { "Call window" }, short(t, 60))); }
    if s.audio_active { n += 2; why.push("Playing sound now".to_string()); }
    if s.mic { n += 2; why.push("Using the microphone now".to_string()); }
    let c = if n >= 5 { "high" } else if n >= 3 { "medium" } else { "low" };
    (n, c, why)
}
/// The candidate to record without asking: exactly one high-confidence one (pure; tested). Otherwise the page shows a
/// short list to pick from.
pub fn auto_pick(list: &[Candidate]) -> Option<&Candidate> {
    let mut high = list.iter().filter(|c| c.confidence == "high");
    match (high.next(), high.next()) { (Some(c), None) => Some(c), _ => None }
}
fn short(s: &str, n: usize) -> String { if s.chars().count() > n { s.chars().take(n - 1).collect::<String>() + "…" } else { s.to_string() } }

pub fn loopback_supported() -> bool { windows_build() >= LOOPBACK_BUILD }

/// The top process of an app's tree: the furthest parent with the same exe name (Teams and browsers run many).
pub fn tree_root(procs: &HashMap<u32, (u32, String)>, pid: u32) -> u32 {
    let Some((_, exe)) = procs.get(&pid) else { return pid };
    let (mut root, mut seen) = (pid, HashSet::new());
    while let Some((parent, _)) = procs.get(&root) {
        if !seen.insert(root) { break; }
        match procs.get(parent) { Some((_, e)) if e == exe && *parent != root => root = *parent, _ => break }
    }
    root
}
fn in_tree(procs: &HashMap<u32, (u32, String)>, pid: u32, root: u32) -> bool {
    let (mut p, mut n) = (pid, 0);
    while n < 64 { if p == root { return true; } match procs.get(&p) { Some((parent, _)) if *parent != p => { p = *parent; n += 1; } _ => return false } }
    false
}
/// The meeting apps that can be recorded now, those that look like they are in a call first.
pub fn scan() -> Vec<Candidate> {
    let procs = processes();
    let titles = window_titles();
    let (audio, mic) = (active_audio_pids(), mic_pids());
    let mut seen = HashSet::new();
    let mut out = vec![];
    for (&pid, (_, exe)) in &procs {
        let Some(&(_, name, words, browser)) = PROVIDERS.iter().find(|p| p.0 == exe) else { continue };
        let root = tree_root(&procs, pid);
        if !seen.insert(root) { continue; }
        let tree: Vec<u32> = procs.keys().copied().filter(|p| in_tree(&procs, *p, root)).collect();
        let all_titles: Vec<&String> = tree.iter().filter_map(|p| titles.get(p)).flatten().collect();
        let (call, weak) = call_title(all_titles.iter().copied(), words);
        let sig = Signals { running: true, any_window: all_titles.first().map(|t| t.to_string()), call_window: call.clone(), weak, audio_active: tree.iter().any(|p| audio.contains(p)), mic: tree.iter().any(|p| mic.contains(p)) };
        if !listed(browser, &sig) { continue; }
        let (n, c, why) = score(&sig);
        let title = call.or(sig.any_window).unwrap_or_else(|| name.to_string());
        out.push(Candidate { pid: root, provider: name.into(), title: short(&title, 80), exe: exe.clone(), confidence: c.into(), score: n, reasons: why, isolated: !browser, browser });
    }
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.provider.cmp(&b.provider)));
    out
}

// ---------------------------------------------------------------- WAV files
/// A 44-byte PCM WAV header for `data_bytes` of audio (pure; tested).
pub fn wav_header(data_bytes: u32, rate: u32, channels: u16, bits: u16) -> [u8; 44] {
    let block = channels as u32 * bits as u32 / 8;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF"); h[4..8].copy_from_slice(&(36u32.saturating_add(data_bytes)).to_le_bytes()); h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt "); h[16..20].copy_from_slice(&16u32.to_le_bytes()); h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&channels.to_le_bytes()); h[24..28].copy_from_slice(&rate.to_le_bytes()); h[28..32].copy_from_slice(&(rate * block).to_le_bytes());
    h[32..34].copy_from_slice(&(block as u16).to_le_bytes()); h[34..36].copy_from_slice(&bits.to_le_bytes());
    h[36..40].copy_from_slice(b"data"); h[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    h
}
/// Streams PCM to `<path>.part` and makes it `<path>` when finished; never holds the recording in memory.
const CHUNK_BYTES: u64 = RATE as u64 * BLOCK as u64 * 600;
pub struct WavWriter { file: File, part: PathBuf, path: PathBuf, pub bytes: u64, current_bytes: u64, index: usize, last_fix: Instant }
// Read a completed 20-second span from the recorder's append-only PCM, without touching its writer.
pub(crate) fn live_window(wav: &Path, seconds: u64, out: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let start = seconds * u64::from(RATE) * u64::from(BLOCK);
    let size = 20 * RATE * BLOCK;
    let source = piece(&part_path(wav), (start / CHUNK_BYTES) as usize);
    let offset = 44 + start % CHUNK_BYTES;
    let mut src = match File::open(source) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        other => other?,
    };
    if src.metadata()?.len() < offset + u64::from(size) { return Ok(false); }
    src.seek(SeekFrom::Start(offset))?;
    let mut dest = File::create(out)?;
    dest.write_all(&wav_header(size, RATE, CHANNELS, BITS))?;
    Ok(std::io::copy(&mut src.take(u64::from(size)), &mut dest)? == u64::from(size))
}
pub(crate) fn live_mic_window(wav:&Path,seconds:u64,out:&Path)->std::io::Result<bool>{
    if !wav.is_file(){return live_window(wav,seconds,out)}
    // A disconnected microphone may already be finalized while the meeting track keeps growing.
    let bytes=crate::cloud_ai::recording::read_track(wav,seconds*u64::from(RATE),20,false)?;
    if !bytes.is_empty(){
        let mut file=File::create(out)?;
        file.write_all(&wav_header(bytes.len() as u32,RATE,CHANNELS,BITS))?;
        file.write_all(&bytes)?;
    }
    Ok(true)
}
fn piece(first: &Path, index: usize) -> PathBuf {
    if index == 0 { return first.to_owned(); }
    let mut name = first.as_os_str().to_owned();
    name.push(format!(".{index:06}"));
    PathBuf::from(name)
}
// Copy only intact PCM frames. RF64 lets tools read a joined recording beyond RIFF's 4 GiB limit.
fn assemble(first: &Path, target: &Path) -> std::io::Result<()> {
    let mut sources = Vec::new();
    let mut total = 0u64;
    for i in 0.. {
        let p = piece(first, i);
        let size = match std::fs::metadata(&p) {
            Ok(m) => m.len().saturating_sub(44) / BLOCK as u64 * BLOCK as u64,
            Err(e) if i > 0 && e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e),
        };
        total += size;
        sources.push((p, size));
    }
    let mut out = tempfile::NamedTempFile::new_in(target.parent().unwrap_or(Path::new(".")))?;
    if total <= u32::MAX as u64 - 36 {
        out.write_all(&wav_header(total as u32, RATE, CHANNELS, BITS))?;
    } else {
        out.write_all(b"RF64\xff\xff\xff\xffWAVEds64\x1c\0\0\0")?;
        out.write_all(&(total + 72).to_le_bytes())?;
        out.write_all(&total.to_le_bytes())?;
        out.write_all(&(total / BLOCK as u64).to_le_bytes())?;
        out.write_all(&0u32.to_le_bytes())?;
        out.write_all(&wav_header(u32::MAX, RATE, CHANNELS, BITS)[12..])?;
    }
    for (path, size) in &sources {
        let mut f = File::open(path)?;
        f.seek(SeekFrom::Start(44))?;
        if std::io::copy(&mut std::io::Read::take(f, *size), &mut out)? != *size {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
    }
    out.as_file().sync_all()?;
    out.persist_noclobber(target).map_err(|e| e.error)?;
    // Remove the recovery marker first. A crash during cleanup must not publish the recording twice.
    for (path, _) in sources { let _ = std::fs::remove_file(path); }
    Ok(())
}
impl WavWriter {
    pub fn create(path: &Path) -> std::io::Result<Self> {
        let part = part_path(path);
        let mut file = OpenOptions::new().write(true).create_new(true).open(&part)?;
        file.write_all(&wav_header(0, RATE, CHANNELS, BITS))?;
        Ok(Self { file, part, path: path.to_path_buf(), bytes: 0, current_bytes: 0, index: 0, last_fix: Instant::now() })
    }
    pub fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        let mut pending = data;
        while !pending.is_empty() {
            if self.current_bytes == CHUNK_BYTES {
                self.fix_header()?;
                self.file.sync_all()?;
                let mut next = OpenOptions::new().write(true).create_new(true).open(piece(&self.part, self.index + 1))?;
                next.write_all(&wav_header(0, RATE, CHANNELS, BITS))?;
                self.file = next;
                self.index += 1;
                self.current_bytes = 0;
            }
            let n = pending.len().min((CHUNK_BYTES - self.current_bytes) as usize);
            self.file.write_all(&pending[..n])?;
            self.bytes += n as u64;
            self.current_bytes += n as u64;
            pending = &pending[n..];
        }
        // Periodically ask the OS to persist both PCM and the updated header for power-loss recovery.
        if self.last_fix.elapsed() > Duration::from_secs(5) {
            self.fix_header()?;
            self.file.sync_data()?;
            self.last_fix = Instant::now();
        }
        Ok(())
    }
    fn fix_header(&mut self) -> std::io::Result<()> {
        let h = wav_header(self.current_bytes as u32, RATE, CHANNELS, BITS);
        self.file.seek(SeekFrom::Start(0))?; self.file.write_all(&h)?; self.file.seek(SeekFrom::End(0))?; self.file.flush()
    }
    pub fn finish(mut self) -> std::io::Result<PathBuf> {
        self.fix_header()?;
        self.file.sync_all()?;
        drop(self.file);
        if self.index == 0 { std::fs::rename(&self.part, &self.path)?; }
        else { assemble(&self.part, &self.path)?; }
        Ok(self.path)
    }
}
pub fn part_path(p: &Path) -> PathBuf { let mut s = p.as_os_str().to_owned(); s.push(".part"); PathBuf::from(s) }
/// Makes a `.part` left by a crash a proper WAV next to it (header from its length, no audio dropped) and returns the
/// new path. Never overwrites a file (pure file work; tested).
pub fn recover(part: &Path) -> std::io::Result<PathBuf> {
    let len = std::fs::metadata(part)?.len();
    if len < 44 { std::fs::remove_file(part)?; return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "empty")); }
    let data = ((len - 44) / BLOCK as u64 * BLOCK as u64).min(u32::MAX as u64 - 64) as u32;
    let mut f = OpenOptions::new().write(true).open(part)?;
    f.write_all(&wav_header(data, RATE, CHANNELS, BITS))?;
    f.set_len(44 + data as u64)?;
    drop(f);
    let wav = PathBuf::from(part.to_string_lossy().trim_end_matches(".part"));
    let stem = wav.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let target = unique(wav.parent().unwrap_or(Path::new(".")), &format!("{stem} (recovered)"), "wav");
    if piece(part, 1).exists() { assemble(part, &target)?; } else { std::fs::rename(part, &target)?; }
    Ok(target)
}
/// `<dir>/<stem>.<ext>`, or `<stem> (2).<ext>` and so on when taken (by a file or a .part).
pub fn unique(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    for i in 1..1000 {
        let name = if i == 1 { format!("{stem}.{ext}") } else { format!("{stem} ({i}).{ext}") };
        let p = dir.join(&name);
        if !p.exists() && !part_path(&p).exists() { return p; }
    }
    dir.join(format!("{stem} {}.{ext}", uuid::Uuid::new_v4().simple()))
}
/// A file name from a meeting title: no characters Windows refuses, no dots at the end, at most 60 characters. Pure; tested.
pub fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(60).collect();
    let t = t.trim_end_matches(['.', ' ']).to_string();
    let reserved = ["con", "prn", "aux", "nul", "com1", "lpt1"];
    if t.is_empty() || reserved.contains(&t.to_lowercase().as_str()) { "Meeting".into() } else { t }
}

// ---------------------------------------------------------------- capture
// Marker only: the completion may come on any thread.

/// What is captured: one app's tree, the whole PC's output (the default device), or the default microphone.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Source { Process(u32), System, Mic }

/// Shared between the capture threads and the commands.
struct Live {
    stop: AtomicBool, paused: AtomicBool, level: AtomicU32, mic_level: AtomicU32,
    /// Milliseconds recorded (pauses excluded).
    recorded_ms: AtomicU64,
    error: Mutex<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Meta {
    pub id: String, pub title: String, pub provider: String, pub started: i64, pub duration_s: f64,
    /// "app" (one process tree), "tab" (one browser tab), "browser" (all of a browser's tabs) or "system" (everything the PC plays).
    pub mode: String, pub isolated: bool, pub mic: bool, #[serde(default)] pub recovered: bool,
    #[serde(default)] pub note: String,
    #[serde(default)] pub ai_source: String,
    #[serde(default)] pub ai_target: String,
}
type CloudSession = crate::cloud_ai::recording::Session;
enum MeetingAi {
    Off,
    Local,
    LocalCloud(CloudSession),
    Cloud(CloudSession),
    LiveCloud(thread::JoinHandle<Result<CloudSession,String>>),
}
impl MeetingAi {
    fn finish(self, app: &AppHandle, wav: &Path, id: &str, mic: bool) -> Result<(),String> {
        match self {
            Self::Off => Ok(()),
            Self::LocalCloud(ref session) => if crate::local_ai::transcribe_after_recording(app,id,Some(session)) {Ok(())}else{Err("Local transcription stopped. The recording is kept.".into())},
            Self::Local => if crate::local_ai::transcribe_after_recording(app,id,None) { Ok(()) } else { Err("Local transcription stopped. The recording is kept.".into()) },
            Self::Cloud(mut session) => session.finish(app,wav,mic),
            Self::LiveCloud(worker) => worker.join().map_err(|_| "Cloud transcription interrupted.")??.finish(app,wav,mic),
        }
    }
}
struct Recording { ai: MeetingAi, caption: Arc<Mutex<String>>, meta: Meta, live: Arc<Live>, threads: Vec<thread::JoinHandle<Result<PathBuf, String>>>, started: Instant, wav: PathBuf }
// Recovery must never reopen a writer between starting its thread and publishing CURRENT,
 // or while finish() is joining the writers and publishing their WAVs.
static CAPTURE_FILES: Mutex<()> = Mutex::new(());
static QUEUED: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub(crate) fn manual_ai_allowed(id: &str) -> Result<(),String> {
    if QUEUED.lock().map_err(|e| e.to_string())?.iter().any(|active| active == id) { Err("Meeting AI is already processing this recording.".into()) } else { Ok(()) }
}
static CURRENT: Mutex<Option<Recording>> = Mutex::new(None);
/// Whether a recording runs (AI jobs wait for it: recording comes first).
pub fn is_recording() -> bool { CURRENT.lock().map_or(false, |c| c.is_some()) }

fn write_zeros(wav: &mut WavWriter, mut bytes: usize, zeros: &[u8]) -> std::io::Result<()> { while bytes > 0 { let n = bytes.min(zeros.len()); wav.write(&zeros[..n])?; bytes -= n; } Ok(()) }
fn write_error(e: &std::io::Error) -> String {
    if e.raw_os_error() == Some(112) { "The disk is full. The recording stopped and keeps what was saved.".into() } else { format!("Could not write the recording: {e}") }
}

// ---------------------------------------------------------------- settings and history
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Settings { folder: String, consent_seen: bool }
fn settings_path(app: &AppHandle) -> Option<PathBuf> { app.path().app_data_dir().ok().map(|d| d.join("meeting.json")) }
fn settings(app: &AppHandle) -> Settings { settings_path(app).and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
fn save_settings(app: &AppHandle, s: &Settings) { if let Some(p) = settings_path(app) { if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); } let _ = std::fs::write(p, serde_json::to_vec_pretty(s).unwrap_or_default()); } }
pub fn folder(app: &AppHandle) -> PathBuf {
    let s = settings(app);
    let f = if s.folder.is_empty() { documents().join("Sora Recordings") } else { PathBuf::from(s.folder) };
    let _ = std::fs::create_dir_all(&f);
    f
}
/// The sound file of a recording: `<stem>.opus` once compressed, else `<stem>.wav`.
pub fn audio_of(dir: &Path, stem: &str) -> Option<PathBuf> {
    if let Some(name) = archive_name(dir,stem) {
        let archived = dir.join(name);
        if archived.is_file() { return Some(archived); }
    }
    ["opus", "wav"].iter().map(|x| dir.join(format!("{stem}.{x}"))).find(|p| p.is_file())
}
fn archive_name(dir: &Path, stem: &str) -> Option<&'static str> {
    if !dir.join("data").is_dir() { return None; }
    let id = dir.file_name()?.to_str()?;
    if stem == id { Some("Rekaman.opus") } else if stem.strip_suffix(" (mic)") == Some(id) { Some("Mikrofon.opus") } else { None }
}
fn meeting_folder(root: &Path, name: &str) -> Option<PathBuf> {
    let p = root.join(name);
    if !p.is_dir() || p.canonicalize().ok()?.parent()? != root.canonicalize().ok()? { return None; }
    if !p.join("data").is_dir() || p.join("data").canonicalize().ok()?.parent()? != p.canonicalize().ok()? { return None; }
    Some(p)
}
pub fn artifact(wav: &Path, id: &str, suffix: &str) -> PathBuf {
    let dir = wav.parent().unwrap_or(Path::new("."));
    if dir.file_name().and_then(|s| s.to_str()) == Some(id) && dir.join("data").is_dir() {
        let data = dir.join("data");
        let named = data.join(if suffix == "json" { "meeting.json" } else { suffix });
        let previous = data.join(format!("{id}.{suffix}"));
        if !named.exists() && previous.exists() { previous } else { named }
    } else { dir.join(format!("{id}.{suffix}")) }
}
fn recording_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![root.to_owned()];
    if let Ok(entries) = std::fs::read_dir(root) {
        dirs.extend(entries.flatten().filter_map(|e| meeting_folder(root, e.file_name().to_str()?)));
    }
    dirs
}
/// The plain files of one recording while it is worked on (see meeting_store.rs), from its id: its sound and its notes.
/// None for a sealed recording, or an id that is not a plain name (no paths from the page).
pub fn files_of(app: &AppHandle, id: &str) -> Option<(PathBuf, PathBuf)> {
    if id.is_empty() || id.contains(['\\', '/', ':']) || id.contains("..") { return None; }
    let dir = work_root(app);
    let nested = meeting_folder(&dir, id);
    audio_of(nested.as_deref().unwrap_or(&dir), id).or_else(|| audio_of(&dir, id)).map(|a| { let meta = artifact(&a, id, "json"); (a, meta) })
}

// ---------------------------------------------------------------- compression
/// Speech at 32 kbit/s Opus, mono: about 14 MB an hour instead of about 690 MB of WAV.
const OPUS_RATE: &str = "32k";
pub fn compress_file(ffmpeg: &Path, wav: &Path) -> Result<PathBuf, String> {
    let out = wav.parent().and_then(|dir| archive_name(dir,wav.file_stem()?.to_str()?).map(|name| dir.join(name))).unwrap_or_else(|| wav.with_extension("opus"));
    let part = wav.with_extension("opus.part");
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-protocol_whitelist", "file", "-i"]).arg(wav)
        .args(["-vn", "-ac", "1", "-c:a", "libopus", "-b:a", OPUS_RATE, "-application", "voip", "-f", "opus"]).arg(&part)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let (mut child, _job) = crate::convert::engines::spawn_jobbed(&mut cmd)?;
    below_normal(&child);
    let ok = child.wait().map_err(|e| e.to_string())?.success();
    let size = std::fs::metadata(&part).map_or(0, |m| m.len());
    if !ok || size < 200 { let _ = std::fs::remove_file(&part); return Err("Compression failed; the WAV is kept.".into()); }
    std::fs::rename(&part, &out).map_err(|e| { let _ = std::fs::remove_file(&part); e.to_string() })?;
    // A WAV still open elsewhere (a player) stays; the Opus copy is used from now on.
    let _ = std::fs::remove_file(wav);
    Ok(out)
}
/// Transcribes the original tracks first, then compresses them in the background. A failed transcript keeps the originals.
pub(crate) fn processing_note(app: &AppHandle, wav: &Path, id: &str, message: &str) {
    let path = artifact(wav,id,"json");
    if let Some(mut meta) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Meta>(&b).ok()) {
        if !meta.note.is_empty() { meta.note.push(' '); }
        meta.note.push_str(message);
        if let Ok(bytes) = serde_json::to_vec_pretty(&meta) { let _ = crate::local_ai::atomic_save(&path,&bytes); }
    }
    crate::notices::meeting(app,"Meeting AI",message);
    let _ = app.emit("meeting-history", ());
}
fn compress_later(app: &AppHandle, id: Option<&str>, wavs: Vec<PathBuf>, transcribe: Option<(MeetingAi,PathBuf,String,bool)>) {
    let app = app.clone();
    // The recording stays plain until this is done, then is sealed.
    let hold = id.map(|id| Hold::new(&app, id));
    thread::spawn(move || {
        let _hold = hold;
        if let Some((ai,wav,id,mic)) = transcribe {
            let result = ai.finish(&app,&wav,&id,mic);
            if let Ok(mut queue) = QUEUED.lock() { queue.retain(|active| active != &id); }
            if let Err(message) = result { processing_note(&app,&wav,&id,&message); return; }
        }
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock();
        // Without FFmpeg the WAV stays (and is transcribed as it is).
        let ffmpeg = app.path().app_cache_dir().ok().and_then(|d| crate::convert::engines::Engine::Ffmpeg.prepare(&d.join("converter")).ok());
        if let Some((ffmpeg, _locks)) = &ffmpeg { for w in wavs { if w.is_file() { let _ = compress_file(ffmpeg, &w); } } }
        let _ = app.emit("meeting-history", ());
        drop(_one);
    });
}
pub(crate) fn archive_originals(app: &AppHandle, id: &str) {
    if let Some((wav,_)) = files_of(app,id) {
        if wav.extension().and_then(|s| s.to_str()) == Some("wav") {
            let mic = wav.with_file_name(format!("{id} (mic).wav"));
            let mut tracks = vec![wav];
            if mic.is_file() { tracks.push(mic); }
            compress_later(app,Some(id),tracks,None);
        }
    }
}
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }
fn feature_on(app: &AppHandle) -> Result<(), String> { if crate::desktop::preferences(app).feature_meeting { Ok(()) } else { Err("Turn on Meeting recorder in Settings > Labs first.".into()) } }

pub(crate) fn recover_on_start(app: &AppHandle) {
    if crate::desktop::preferences(app).feature_meeting {
        let app = app.clone();
        thread::spawn(move || { if let Ok(dir) = share_temp(&app) { vault::shred_dir(&dir); } recover_all(&app, true) });
    }
}

/// Repairs `.part` files a crash left behind, encrypts what an older Sora left plain, and seals every plain recording
/// nothing uses (only while nothing records).
fn recover_all(app: &AppHandle, startup: bool) {
    let Ok(_files) = CAPTURE_FILES.try_lock() else { return };
    if CURRENT.lock().map_or(true, |c| c.is_some()) { return; }
    repair_parts(app, &work_root(app), startup, true);
    // An older plain recording is sealed as it is, right after (compressing it there would race the sealing).
    repair_parts(app, &folder(app), startup, false);
    migrate_plain(app);
    settle_all(app);
}
fn repair_parts(app: &AppHandle, root: &Path, startup: bool, compress: bool) {
    let root = root.to_path_buf();
    for dir in recording_dirs(&root) {
    let Ok(list) = std::fs::read_dir(&dir) else { continue };
    for e in list.flatten() {
        let p = e.path();
        if !p.to_string_lossy().ends_with(".wav.part") { continue; }
        if startup {
            let Some(stem) = p.file_name().and_then(|s| s.to_str()).and_then(|s| s.strip_suffix(".wav.part")) else { continue };
            let id = stem.strip_suffix(" (mic)").unwrap_or(stem);
            if dir != root && dir.file_name().and_then(|s| s.to_str()) != Some(id) { continue; }
            if !artifact(&p,id,"json").is_file() { continue; }
        }
        if dir != root {
            let target = PathBuf::from(p.to_string_lossy().trim_end_matches(".part"));
            if !target.exists() && assemble(&p, &target).is_ok() {
                if let Some(id) = dir.file_name().and_then(|x| x.to_str()) {
                    if compress { compress_later(app, Some(id), vec![target.clone()], None); }
                    let path = artifact(&target, id, "json");
                    if let Ok(mut meta) = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Meta>(&b).map_err(|e| e.to_string())) {
                        meta.recovered = true;
                        meta.duration_s = meta.duration_s.max(std::fs::metadata(&target).map_or(0.0, |m| m.len().saturating_sub(44) as f64 / (RATE * BLOCK) as f64));
                        let _ = std::fs::write(path, serde_json::to_vec(&meta).unwrap_or_default());
                    }
                }
                let _ = app.emit("meeting-history", ());
            }
            continue;
        }
        let old_meta = PathBuf::from(p.to_string_lossy().trim_end_matches(".wav.part").to_string() + ".json");
        if let Ok(wav) = recover(&p) {
            compress_later(app, None, vec![wav.clone()], None);
            let mut meta: Meta = std::fs::read(&old_meta).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            meta.id = wav.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            meta.recovered = true;
            meta.duration_s = std::fs::metadata(&wav).map_or(0.0, |m| (m.len().saturating_sub(44)) as f64 / (RATE * BLOCK) as f64);
            if meta.title.is_empty() { meta.title = "Recovered recording".into(); }
            let _ = std::fs::write(wav.with_extension("json"), serde_json::to_vec_pretty(&meta).unwrap_or_default());
            if old_meta != wav.with_extension("json") { let _ = std::fs::remove_file(&old_meta); }
        }
    }
}

}
// ---------------------------------------------------------------- commands
#[derive(Serialize)]
pub struct ScanResult { candidates: Vec<Candidate>, pick: Option<u32>, build: u32, isolation: bool, recording: bool }
#[tauri::command]
pub async fn meeting_scan(app: AppHandle) -> Result<ScanResult, String> {
    feature_on(&app)?;
    let list = tauri::async_runtime::spawn_blocking(scan).await.map_err(|e| e.to_string())?;
    let build = windows_build();
    let pick = auto_pick(&list).filter(|c| c.isolated).map(|c| c.pid);
    Ok(ScanResult { pick, candidates: list, build, isolation: build >= LOOPBACK_BUILD, recording: CURRENT.lock().map_or(false, |c| c.is_some()) })
}
#[derive(Deserialize)]
pub struct StartRequest {
    /// The process (tree root) to record; 0 with mode "system".
    pid: u32,
    /// "app", "browser" or "system".
    mode: String,
    #[serde(default)] mic: bool,
    /// Required for "browser" and "system": you were told this records more than the meeting.
    #[serde(default)] broad_ok: bool,
    #[serde(default)] title: String,
    #[serde(default)] provider: String,
}
/// The meeting service a browser window shows, from its title ("Meet - Weekly sync", "… | Microsoft Teams") (pure; tested).
pub fn service_in(title: &str) -> Option<&'static str> {
    let t = title.to_lowercase();
    if t.contains("meet.google.com") || t.contains("google meet") || t.starts_with("meet -") || t.starts_with("meet –") { Some("Google Meet") }
    else if t.contains("microsoft teams") { Some("Microsoft Teams") }
    else if t.contains("zoom") { Some("Zoom") }
    else if t.contains("webex") { Some("Webex") }
    else { None }
}
/// Starts recording. Refuses (never widens on its own): process capture on an old Windows build, a browser or the
/// whole PC without `broad_ok`, a pid that is not a meeting app found by the scan.
#[tauri::command]
pub async fn meeting_start(app: AppHandle, req: StartRequest) -> Result<Value, String> {
    feature_on(&app)?;
    if CURRENT.lock().map_err(|e| e.to_string())?.is_some() { return Err("Already recording.".into()); }
    let mut service: Option<&'static str> = None;
    let source = match req.mode.as_str() {
        "app" | "browser" => {
            if !loopback_supported() { return Err(format!("Isolation unavailable: recording one app needs Windows build {LOOPBACK_BUILD} or later (this PC has {}). Sora will not record all PC audio instead unless you choose that.", windows_build())); }
            let found = tauri::async_runtime::spawn_blocking(scan).await.map_err(|e| e.to_string())?;
            let c = found.iter().find(|c| c.pid == req.pid).ok_or("That meeting is gone. Scan again.")?;
            if c.browser != (req.mode == "browser") { return Err("That app changed. Scan again.".into()); }
            if c.browser && !req.broad_ok { return Err("A browser meeting records all of the browser's tabs. Confirm first.".into()); }
            if c.browser { service = service_in(&c.title); }
            Source::Process(req.pid)
        }
        "system" => { if !req.broad_ok { return Err(format!("Recording all {} audio needs your confirmation.", crate::platform::MACHINE)); } Source::System }
        _ => return Err("Unknown recording mode.".into()),
    };
    if req.mic { tauri::async_runtime::spawn_blocking(ask_microphone).await.map_err(|e| e.to_string())?; }
    cancel_pending();
    // A meeting in a browser is named by its service (Google Meet), so it gets that logo; else the browser's name.
    let provider = if req.mode == "system" { format!("All {} audio", crate::platform::MACHINE) } else { service.map_or_else(|| req.provider.clone(), str::to_string) };
    begin(&app, Input::Os(source), &req.mode, &req.title, provider, req.mic)?;
    Ok(state_json())
}
/// What the main track comes from.
enum Input { Os(Source), Tab(mpsc::Receiver<Vec<u8>>) }
fn cancel_pending() { if let Some((cancel, _)) = PENDING.lock().ok().and_then(|mut p| p.take()) { cancel.store(true, Ordering::SeqCst); } }
/// Opens the recording page in the browser of `pid`. The recording starts only when that page has a tab with sound.
#[tauri::command]
pub async fn meeting_tab_open(app: AppHandle, pid: u32, mic: bool) -> Result<Value, String> {
    feature_on(&app)?;
    if is_recording() { return Err("Already recording.".into()); }
    let found = tauri::async_runtime::spawn_blocking(scan).await.map_err(|e| e.to_string())?;
    let c = found.into_iter().find(|c| c.pid == pid && c.browser).ok_or("That meeting is gone. Scan again.")?;
    if !TAB_BROWSERS.contains(&c.exe.as_str()) { return Err("This browser cannot share a tab's sound.".into()); }
    let program = exe_path(pid).ok_or("Could not find that browser.")?;
    if mic { tauri::async_runtime::spawn_blocking(ask_microphone).await.map_err(|e| e.to_string())?; }
    let (server, url) = tab::bind()?;
    cancel_pending();
    let cancel = Arc::new(AtomicBool::new(false));
    *PENDING.lock().map_err(|e| e.to_string())? = Some((cancel.clone(), c.provider.clone()));
    let (address, flag) = (url.clone(), cancel);
    thread::spawn(move || {
        let provider = service_in(&c.title).map_or_else(|| c.provider.clone(), str::to_string);
        let mine = flag.clone();
        let clear = move || { if let Ok(mut p) = PENDING.lock() { if p.as_ref().is_some_and(|(f, _)| Arc::ptr_eq(f, &mine)) { *p = None; } } };
        tab::serve(server, &address, &flag, || {
            feature_on(&app)?;
            let (audio, rx) = mpsc::channel();
            let live = begin(&app, Input::Tab(rx), "tab", &c.title, provider, mic)?;
            clear();
            Ok(tab::Feed { live, audio })
        });
        // Cancelled, timed out or finished: the panel leaves its waiting card.
        clear();
        let _ = app.emit("meeting-state", state_json());
    });
    if open_in(&program, &url).is_err() { cancel_pending(); return Err("Could not open the browser.".into()); }
    Ok(state_json())
}
#[tauri::command]
pub fn meeting_tab_cancel() -> Value { cancel_pending(); state_json() }
/// Creates the recording's folder and starts its threads.
fn begin(app: &AppHandle, input: Input, mode: &str, title: &str, provider: String, with_mic: bool) -> Result<Arc<Live>, String> {
    let app = app.clone();
    // Nothing is recorded that could not be encrypted afterwards.
    vault_of(&app)?;
    let dir = work_root(&app);
    let started = now_ms();
    let stamp = crate::meeting::local_stamp();
    let title = if title.trim().is_empty() { "Meeting".to_string() } else { title.trim().to_string() };
    let _files = CAPTURE_FILES.lock().map_err(|e| e.to_string())?;
    if is_recording() { return Err("Already recording.".into()); }
    let base = safe_name(&format!("{stamp} {provider}"));
    let mut index = 1;
    let (id, dir) = loop {
        let id = if index == 1 { base.clone() } else { format!("{base} ({index})") };
        let sub = dir.join(&id);
        index += 1;
        if audio_of(&dir, &id).is_some() || taken(&app, &id) { continue; }
        match std::fs::create_dir(&sub) {
            Ok(()) => { std::fs::create_dir(sub.join("data")).map_err(|e| e.to_string())?; break (id, sub); }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let wav = dir.join(format!("{id}.wav"));
    let prefs = crate::desktop::preferences(&app);
    let local = prefs.feature_local_ai && crate::local_ai::has_meeting_asr(&app);
    let cloud = if prefs.meeting_cloud_audio && (prefs.meeting_source == "cloud" || !local) {
        CloudSession::start(&app,&id,&prefs.meeting_language)
    } else { None };
    let mut ai = if let Some(session) = cloud { if session.route.local {MeetingAi::LocalCloud(session)}else{MeetingAi::Cloud(session)} } else if local { MeetingAi::Local } else { MeetingAi::Off };
    let mut meta = Meta { ai_target:match &ai { MeetingAi::Cloud(s)|MeetingAi::LocalCloud(s)=>s.route.target.clone(), _=>String::new() },ai_source: match &ai { MeetingAi::Cloud(_) => "cloud", MeetingAi::LocalCloud(_) => "hybrid", MeetingAi::Local => "local", _ => "" }.into(), id: id.clone(), title: short(&title, 120), provider, started, duration_s: 0.0, mode: mode.to_string(), isolated: matches!(mode, "app" | "tab"), mic: with_mic, recovered: false, note: String::new() };
    std::fs::write(artifact(&wav, &id, "json"), serde_json::to_vec_pretty(&meta).unwrap_or_default()).map_err(|e| e.to_string())?;
    let live = Arc::new(Live { stop: AtomicBool::new(false), paused: AtomicBool::new(false), level: AtomicU32::new(0), mic_level: AtomicU32::new(0), recorded_ms: AtomicU64::new(0), error: Mutex::new(String::new()) });
    let mut threads = vec![];
    let (tx, rx) = mpsc::channel();
    let target = match &input { Input::Os(Source::Process(pid)) => Some(*pid), _ => None };
    {
        let (live, path, tx) = (live.clone(), wav.clone(), tx.clone());
        match input {
            Input::Os(source) => threads.push(thread::spawn(move || run_capture(source, path, live, tx, false))),
            Input::Tab(audio) => match WavWriter::create(&path) {
                Ok(writer) => { let _ = tx.send(Ok(())); threads.push(thread::spawn(move || tab::run(writer, audio, live))); }
                Err(e) => { let _ = tx.send(Err(format!("Could not create the file: {e}"))); }
            },
        }
    }
    let first = rx.recv_timeout(Duration::from_secs(8)).unwrap_or(Err("The audio engine did not start.".into()));
    if let Err(e) = first {
        live.stop.store(true, Ordering::SeqCst);
        for t in threads { let _ = t.join(); }
        let _ = std::fs::remove_file(&wav); let _ = std::fs::remove_file(part_path(&wav)); let _ = std::fs::remove_file(artifact(&wav, &id, "json"));
        let _ = std::fs::remove_dir(dir.join("data")); let _ = std::fs::remove_dir(&dir);
        return Err(e);
    }
    if with_mic {
        let mic_path = unique(&dir, &format!("{id} (mic)"), "wav");
        let (live2, tx2) = (live.clone(), tx.clone());
        threads.push(thread::spawn(move || run_capture(Source::Mic, mic_path, live2, tx2, true)));
        if let Ok(Err(e)) = rx.recv_timeout(Duration::from_secs(8)) { meta.mic=false; if let Ok(mut m) = live.error.lock() { *m = format!("Recording without the microphone: {e}"); } }
    }
    let mic=meta.mic;
    let caption = Arc::new(Mutex::new(String::new()));
    if prefs.meeting_realtime {
        let (app, live, id, path, caption) = (app.clone(), live.clone(), id.clone(), wav.clone(), caption.clone());
        match ai {
            MeetingAi::Cloud(mut session) => {
                ai = MeetingAi::LiveCloud(thread::spawn(move || {
                    let mut show = |line: &str| { if let Ok(mut c) = caption.lock() { *c = line.into(); } };
                    if let Err(message) = session.transcribe(&app,&path,mic,true,|| live.stop.load(Ordering::SeqCst),&mut show) {
                        show(&message);
                        return Err(message);
                    }
                    Ok(session)
                }));
            }
            MeetingAi::Local | MeetingAi::LocalCloud(_) => { thread::spawn(move || crate::local_ai::live_transcript(&app,&id,&path,mic,&caption,|| live.stop.load(Ordering::SeqCst))); }
            _ => {}
        }
    }
    *CURRENT.lock().map_err(|e| e.to_string())? = Some(Recording { ai, caption:caption.clone(), meta: meta.clone(), live: live.clone(), threads, started: Instant::now(), wav:wav.clone() });
    crate::notch_ui::set_recording(true);
    crate::notices::meeting(&app, "Recording", &format!("{} · {}", meta.provider, match meta.mode.as_str() { "tab" => "only that tab's sound", "app" => "only this app's sound", _ => "includes other sound" }));
    watch(app.clone(), live.clone(), target);
    Ok(live)
}
/// Require an explicit end status and sustained quiet before saving.
pub const ENDED_QUIET: Duration = Duration::from_secs(30);
/// Below this peak (16-bit) the meeting is silent.
const QUIET_PEAK: u32 = 300;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CallWindow { Active, Reconnecting, Ended, Missing }

fn call_state<'a>(titles: impl Iterator<Item=&'a String>, words: &[&str], browser: bool) -> CallWindow {
    let mut state = CallWindow::Missing;
    for title in titles {
        let title = title.to_lowercase();
        let call = words.iter().any(|word| title.contains(word));
        let labels = title.replace(" - ", "|").replace(" – ", "|").replace(" — ", "|");
        let ended = labels.split('|').any(|part| matches!(part.trim().trim_end_matches('.'),
            "meeting ended" | "this meeting has ended" | "you left the meeting" | "rapat telah berakhir" | "anda keluar dari rapat"));
        let reconnecting = labels.split('|').any(|part|
            matches!(part.trim().trim_end_matches(['.', '…']), "reconnecting" | "connection lost" | "menyambungkan kembali" | "menghubungkan kembali" | "koneksi terputus"));
        if reconnecting && (call || !browser) { state = CallWindow::Reconnecting; }
        else if ended && (call || !browser) { if state == CallWindow::Missing { state = CallWindow::Ended; } }
        else if call { return CallWindow::Active; }
    }
    state
}

fn call_window(pid: u32) -> Option<CallWindow> {
    let procs = processes();
    let exe = &procs.get(&pid)?.1;
    let (_, _, words, browser) = PROVIDERS.iter().find(|p| p.0 == exe)?;
    let titles = window_titles();
    Some(call_state(procs.keys().filter(|p| in_tree(&procs, **p, pid))
        .filter_map(|p| titles.get(p)).flatten(), words, *browser))
}

#[derive(Default)]
struct CallInterruption { since: Option<(CallWindow, Instant)> }
impl CallInterruption {
    fn stop_reason(&mut self, state: CallWindow, now: Instant, last_sound: Instant) -> Option<&'static str> {
        let (limit, reason) = match state {
            // A hidden tab, a renamed window and a silent lobby can all look missing.
            CallWindow::Active | CallWindow::Missing => { self.since = None; return None; }
            CallWindow::Ended => (ENDED_QUIET, "The meeting ended, so the recording stopped."),
            CallWindow::Reconnecting => (Duration::from_secs(60), "The call stayed disconnected for a minute. Recording saved."),
        };
        if !self.since.is_some_and(|(previous, _)| previous == state) { self.since = Some((state, now)); }
        let (_, since) = self.since?;
        (now.duration_since(since.max(last_sound)) >= limit).then_some(reason)
    }
}
/// Ends the recording the moment a capture thread stops by itself (app closed, disk full, device lost), or when the
/// meeting it records has ended or its connection has been lost for a minute.
fn watch(app: AppHandle, live: Arc<Live>, target: Option<u32>) {
    thread::spawn(move || {
        let mut seen_call = target.and_then(call_window).is_some_and(|state| state != CallWindow::Missing);
        let mut interruption = CallInterruption::default();
        let (mut last_sound, mut last_check) = (Instant::now(), Instant::now());
        loop {
            thread::sleep(Duration::from_millis(500));
            let still = CURRENT.lock().map_or(false, |c| c.as_ref().is_some_and(|r| Arc::ptr_eq(&r.live, &live)));
            if !still { return; }
            let _ = app.emit("meeting-state", state_json());
            if live.stop.load(Ordering::SeqCst) { let _ = finish(&app,Some(&live)); return; }
            if live.level.load(Ordering::SeqCst) > QUIET_PEAK { last_sound = Instant::now(); }
            if let (Some(pid), true) = (target, last_check.elapsed() >= Duration::from_secs(2)) {
                last_check = Instant::now();
                let Some(mut state) = call_window(pid) else { interruption.since = None; continue; };
                seen_call |= state != CallWindow::Missing;
                if !seen_call { continue; }
                #[cfg(win)]
                if live.level.load(Ordering::SeqCst) <= QUIET_PEAK && network_disconnected() {
                    state = CallWindow::Reconnecting;
                }
                if let Some(reason) = interruption.stop_reason(state, last_check, last_sound) {
                    if let Ok(mut e) = live.error.lock() { if e.is_empty() { *e = reason.into(); } }
                    let _ = finish(&app,Some(&live));
                    return;
                }
            }
        }
    });
}
fn finish(app: &AppHandle, expected:Option<&Arc<Live>>) -> Result<Value, String> {
    let _files = CAPTURE_FILES.lock().map_err(|e| e.to_string())?;
    let rec={
        let mut current=CURRENT.lock().map_err(|e|e.to_string())?;
        if expected.is_some_and(|live| !current.as_ref().is_some_and(|r|Arc::ptr_eq(&r.live,live))) {return Err("That recording already ended.".into())}
        current.take().ok_or("Not recording.")?
    };
    rec.live.stop.store(true, Ordering::SeqCst);
    let mut errors = vec![];
    let mut saved = vec![];
    for t in rec.threads { match t.join() { Ok(Ok(p)) => saved.push(p), Ok(Err(e)) => errors.push(e), Err(_) => errors.push("A capture thread failed.".into()) } }
    crate::notch_ui::set_recording(false);
    let mut meta = rec.meta;
    meta.duration_s = rec.live.recorded_ms.load(Ordering::SeqCst) as f64 / 1000.0;
    let reason = rec.live.error.lock().map(|e| e.clone()).unwrap_or_default();
    if !reason.is_empty() { meta.note = reason.clone(); }
    let _ = std::fs::write(artifact(&rec.wav, &meta.id, "json"), serde_json::to_vec_pretty(&meta).unwrap_or_default());
    let _ = rec.started;
    crate::notices::meeting(app, if reason.is_empty() { "Recording saved" } else { "Recording stopped" }, &if reason.is_empty() { format!("{} · {}", meta.provider, clock(meta.duration_s)) } else { short(&reason, 80) });
    if let Ok(mut queue) = QUEUED.lock() { queue.push(meta.id.clone()); }
    let _ = app.emit("meeting-state", state_json());
    let _ = app.emit("meeting-history", ());
    compress_later(app, Some(&meta.id), saved, Some((rec.ai,rec.wav,meta.id.clone(),meta.mic)));
    Ok(json!({ "saved": meta, "errors": errors }))
}
fn clock(s: f64) -> String { let s = s.round() as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
#[tauri::command]
pub fn meeting_stop(app: AppHandle) -> Result<Value, String> { finish(&app,None) }
#[tauri::command]
pub fn meeting_pause(paused: bool) -> Result<Value, String> {
    let c = CURRENT.lock().map_err(|e| e.to_string())?;
    let r = c.as_ref().ok_or("Not recording.")?;
    r.live.paused.store(paused, Ordering::SeqCst);
    drop(c);
    Ok(state_json())
}
fn state_json() -> Value {
    let c = CURRENT.lock().ok();
    match c.as_ref().and_then(|c| c.as_ref()) {
        None => match PENDING.lock().ok().and_then(|p| p.as_ref().map(|(_, browser)| browser.clone())) {
            Some(browser) => json!({ "state": "waiting", "provider": browser }),
            None => json!({ "state": "idle" }),
        },
        Some(r) => json!({
            "state": if r.live.paused.load(Ordering::SeqCst) { "paused" } else { "recording" },
            "meta": r.meta, "seconds": r.live.recorded_ms.load(Ordering::SeqCst) as f64 / 1000.0,
            "level": r.live.level.load(Ordering::SeqCst) as f64 / 32768.0, "mic_level": r.live.mic_level.load(Ordering::SeqCst) as f64 / 32768.0,
            "caption": r.caption.lock().map(|v| v.clone()).unwrap_or_default(),
            "warning": r.live.error.lock().map(|e| e.clone()).unwrap_or_default(),
        }),
    }
}
#[tauri::command]
pub fn meeting_state() -> Value { state_json() }
#[derive(Serialize)]
pub struct Item { meta: Meta, size: u64, mic: bool, transcript: bool, summary: bool, encrypted: bool }
/// Recordings, newest first: those being worked on (plain for now) and the sealed ones.
#[tauri::command]
pub async fn meeting_list(app: AppHandle) -> Result<Value, String> {
    feature_on(&app)?;
    tauri::async_runtime::spawn_blocking(move || list(&app)).await.map_err(|e| e.to_string())?
}
fn list(app: &AppHandle) -> Result<Value, String> {
    let app = app.clone();
    recover_all(&app, false);
    let dir = work_root(&app);
    let recording = CURRENT.lock().ok().and_then(|c| c.as_ref().map(|r| r.meta.id.clone())).unwrap_or_default();
    let mut items = vec![];
    let base = dir.clone();
    for dir in recording_dirs(&base) {
    for e in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext != "wav" && ext != "opus" { continue; }
        let id = if dir == base { p.file_stem() } else { dir.file_name() }.map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if dir != base && audio_of(&dir,&id).as_deref() != Some(&p) { continue; }
        if id.ends_with(" (mic)") || id == recording { continue; }
        // While a WAV is being compressed both may exist: list it once.
        if ext == "wav" && p.with_extension("opus").is_file() { continue; }
        let meta: Meta = std::fs::read(artifact(&p, &id, "json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| Meta { id: id.clone(), title: id.clone(), ..Default::default() });
        let size = e.metadata().map_or(0, |m| m.len());
        items.push(Item { meta: Meta { id: id.clone(), ..meta }, size, mic: audio_of(&dir, &format!("{id} (mic)")).is_some(), transcript: artifact(&p, &id, "transcript.json").is_file(), summary: artifact(&p, &id, "summary.json").is_file(), encrypted: false });
    }
    }
    items.extend(sealed_items(&app).into_iter().filter(|i| i.meta.id != recording));
    items.sort_by(|a, b| b.meta.started.cmp(&a.meta.started));
    let s = settings(&app);
    Ok(json!({ "items": items, "folder": folder(&app).display().to_string(), "consent_seen": s.consent_seen }))
}
/// Deletes a recording with everything made from it (mic track, transcript, summary, notes).
#[tauri::command]
pub fn meeting_delete(app: AppHandle, id: String) -> Result<(), String> {
    manual_ai_allowed(&id)?;
    if crate::local_ai::processing(&id) { return Err("Cancel processing before deleting this recording.".into()); }
    if CURRENT.lock().ok().and_then(|c| c.as_ref().map(|r| r.meta.id.clone())).as_deref() == Some(id.as_str()) { return Err("Stop the recording first.".into()); }
    if busy(&id) { return Err("Wait until Sora is done with this recording.".into()); }
    forget(&app, &id)?;
    let _ = app.emit("meeting-history", ());
    Ok(())
}
/// A recording's sound for the panel's player: the meeting app's track, or with `mic` your microphone's. Bytes only, so
/// the page never gets a path; decrypted in memory.
#[tauri::command]
pub async fn meeting_audio(app: AppHandle, id: String, mic: bool) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || sound_read(&app, &id, mic)).await.map_err(|e| e.to_string())?.map(tauri::ipc::Response::new)
}
#[tauri::command]
pub fn meeting_rename(app: AppHandle, id: String, title: String) -> Result<(), String> {
    let mut meta: Meta = note_read(&app, &id, "json").and_then(|b| serde_json::from_slice(&b).ok()).ok_or("That recording is gone.")?;
    meta.title = short(title.trim(), 120);
    note_write(&app, &id, "json", &serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?)
}
#[tauri::command]
pub async fn meeting_pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    let start = folder(&app);
    let aside = crate::Aside::new();
    let _aside = crate::Aside::new();
    let picked = rfd::AsyncFileDialog::new().set_title("Folder for recordings").set_directory(start).pick_folder().await;
    drop(aside);
    let Some(p) = picked else { return Ok(None) };
    let mut s = settings(&app);
    s.folder = p.path().display().to_string();
    save_settings(&app, &s);
    Ok(Some(s.folder))
}
#[tauri::command]
pub fn meeting_consent_seen(app: AppHandle) { let mut s = settings(&app); s.consent_seen = true; save_settings(&app, &s); }


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotated_capture_reassembles_without_losing_the_boundary() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("track.wav");
        let mut w = WavWriter::create(&path).unwrap();
        // A sparse first chunk exercises the real 10-minute threshold.
        w.file.set_len(44 + CHUNK_BYTES - 4).unwrap();
        w.file.seek(SeekFrom::End(0)).unwrap();
        w.bytes = CHUNK_BYTES - 4;
        w.current_bytes = w.bytes;
        w.write(&[1,2,3,4,5,6,7,8]).unwrap();
        assert_eq!(w.index, 1);
        let mut joined = File::open(w.finish().unwrap()).unwrap();
        joined.seek(SeekFrom::End(-8)).unwrap();
        let mut actual = [0;8];
        std::io::Read::read_exact(&mut joined, &mut actual).unwrap();
        assert_eq!(actual,[1,2,3,4,5,6,7,8]);
        assert_eq!(joined.metadata().unwrap().len(),44 + CHUNK_BYTES + 4);
    }
    #[test]
    fn a_browser_meeting_is_named_by_its_service() {
        assert_eq!(service_in("Meet - Weekly sync - Google Chrome"), Some("Google Meet"));
        assert_eq!(service_in("meet.google.com is sharing your screen"), Some("Google Meet"));
        assert_eq!(service_in("Chat | Design review | Microsoft Teams - Microsoft Edge"), Some("Microsoft Teams"));
        assert_eq!(service_in("Zoom Meeting - Google Chrome"), Some("Zoom"));
        assert_eq!(service_in("Inbox - Gmail - Google Chrome"), None);
    }
    fn cand(pid: u32, c: &str) -> Candidate { Candidate { pid, provider: "Zoom".into(), title: String::new(), exe: "zoom.exe".into(), confidence: c.into(), score: 0, reasons: vec![], isolated: true, browser: false } }
    #[test]
    fn signals_add_up_and_a_mute_mic_does_not_matter() {
        assert_eq!(score(&Signals { running: true, ..Default::default() }).1, "low", "an idle app is no meeting");
        assert_eq!(score(&Signals { running: true, audio_active: true, ..Default::default() }).1, "medium", "sound alone could be a video");
        assert_eq!(score(&Signals { running: true, call_window: Some("Zoom Meeting".into()), ..Default::default() }).1, "medium", "a silent call still shows");
        let (n, c, why) = score(&Signals { running: true, call_window: Some("Zoom Meeting".into()), audio_active: true, ..Default::default() });
        assert_eq!((n, c, why.len()), (5, "high", 3));
    }
    #[test]
    fn only_one_sure_meeting_is_picked_by_itself() {
        assert_eq!(auto_pick(&[cand(1, "high"), cand(2, "medium")]).map(|c| c.pid), Some(1));
        assert_eq!(auto_pick(&[cand(1, "high"), cand(2, "high")]), None, "two meetings: ask");
        assert_eq!(auto_pick(&[cand(1, "medium")]), None, "unsure: ask");
        assert_eq!(auto_pick(&[]), None);
        // A title with only a common word is a weak sign: never sure enough to be picked by itself.
        let titles = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let seen = |exe: &str, t: &[&str], audio: bool| { let t = titles(t); let p = PROVIDERS.iter().find(|p| p.0 == exe).unwrap(); let (call_window, weak) = call_title(t.iter(), p.2); Signals { running: true, any_window: t.first().cloned(), call_window, weak, audio_active: audio, mic: false } };
        assert_eq!(score(&seen("webexhost.exe", &["Webex"], false)).1, "low", "the app's own window is no call");
        assert_eq!(score(&seen("webexhost.exe", &["Webex"], true)).1, "medium");
        assert_eq!(score(&seen("ms-teams.exe", &["Meeting notes"], true)).1, "medium");
        assert_eq!(score(&seen("ms-teams.exe", &["Call with Budi"], true)).1, "high");
        assert_eq!(score(&seen("zoom.exe", &["Zoom Meeting"], true)).1, "high");
        let both = seen("ms-teams.exe", &["Meeting notes", "Huddle"], true);
        assert_eq!((both.call_window.as_deref(), both.weak), (Some("Huddle"), false), "a clear title wins");
        // A quiet desktop app with an unknown title can still be chosen; a browser needs a meeting page.
        assert!(listed(false, &seen("zoom.exe", &["Zoom Workplace"], false)));
        assert!(!listed(false, &Signals { running: true, ..Default::default() }), "tray only, silent");
        assert!(!listed(true, &seen("chrome.exe", &["YouTube"], true)));
        assert!(listed(true, &seen("chrome.exe", &["Meet - Weekly"], false)));
        // A Mac without the Screen Recording permission shows no titles: a browser that listens and plays sound is in a call.
        let call = Signals { mic: true, ..seen("chrome.exe", &[], true) };
        assert!(listed(true, &call) && score(&call).1 == "high" && score(&Signals { audio_active: false, ..call }).1 == "medium");
    }
    #[test]
    fn the_tree_root_is_the_topmost_same_app() {
        let p: HashMap<u32, (u32, String)> = [(1, (0, "explorer.exe".to_string())), (10, (1, "ms-teams.exe".into())), (11, (10, "ms-teams.exe".into())), (12, (11, "msedgewebview2.exe".into()))].into_iter().collect();
        assert_eq!(tree_root(&p, 11), 10);
        assert_eq!(tree_root(&p, 10), 10);
        assert!(in_tree(&p, 12, 10) && !in_tree(&p, 1, 10));
        let looped: HashMap<u32, (u32, String)> = [(5, (6, "a.exe".to_string())), (6, (5, "a.exe".into()))].into_iter().collect();
        let _ = tree_root(&looped, 5); // must not hang
    }
    #[test]
    fn names_are_safe_for_windows() {
        assert_eq!(safe_name("2026-11-12 14-03 Zoom: Q4 <plan>?"), "2026-11-12 14-03 Zoom Q4 plan");
        assert_eq!(safe_name("con"), "Meeting");
        assert_eq!(safe_name("..."), "Meeting");
        assert_eq!(safe_name(&"x".repeat(200)).len(), 60);
    }
    #[test]
    fn a_wav_streams_to_disk_and_a_crash_leaves_it_playable() {
        let dir = tempfile::tempdir().unwrap();
        let path = unique(dir.path(), "Meeting", "wav");
        let mut w = WavWriter::create(&path).unwrap();
        w.write(&[1, 0, 2, 0, 3, 0, 4, 0]).unwrap();
        assert!(part_path(&path).exists() && !path.exists(), "a .part while it records");
        let done = w.finish().unwrap();
        let b = std::fs::read(&done).unwrap();
        assert_eq!((&b[0..4], &b[8..12], u32::from_le_bytes(b[40..44].try_into().unwrap()), b.len()), (&b"RIFF"[..], &b"WAVE"[..], 8, 52));
        assert_eq!(unique(dir.path(), "Meeting", "wav").file_name().unwrap(), "Meeting (2).wav", "never over an older file");
        // A crash: a .part with a stale header and half a frame at the end.
        let crashed = dir.path().join("Lost.wav.part");
        let mut data = wav_header(0, RATE, CHANNELS, BITS).to_vec(); data.extend_from_slice(&[9u8; 4 * 10 + 3]);
        std::fs::write(&crashed, &data).unwrap();
        let fixed = recover(&crashed).unwrap();
        assert_eq!(fixed.file_name().unwrap(), "Lost (recovered).wav");
        let b = std::fs::read(&fixed).unwrap();
        assert_eq!((u32::from_le_bytes(b[40..44].try_into().unwrap()), b.len()), (40, 84), "whole frames kept, the torn one dropped");
        assert!(!crashed.exists());
    }
    #[test]
    #[cfg(win)]
    fn the_gpu_library_unpacks_from_sora_itself() {
        let dir = tempfile::tempdir().unwrap();
        let (marker, locks) = crate::convert::engines::Engine::WhisperGpu.prepare(dir.path()).unwrap();
        let folder = marker.parent().unwrap();
        assert!(folder.join("ggml-vulkan.dll").is_file() && folder.join("LICENSE").is_file());
        assert_eq!(locks.len(), 3, "every file is checked and held");
        drop(locks);
        std::fs::write(folder.join("ggml-vulkan.dll"), b"tampered").unwrap();
        let (_, again) = crate::convert::engines::Engine::WhisperGpu.prepare(dir.path()).unwrap();
        assert!(std::fs::metadata(folder.join("ggml-vulkan.dll")).unwrap().len() > 1_000_000, "a changed copy is replaced");
        drop(again);
    }
    #[test]
    #[cfg_attr(not(has_ffmpeg), ignore = "needs the FFmpeg tools/mac-ci/engines.sh builds")]
    fn a_finished_recording_shrinks_to_opus_and_the_wav_goes() {
        let dir = tempfile::tempdir().unwrap();
        let (ffmpeg, _locks) = crate::convert::engines::Engine::Ffmpeg.prepare(&dir.path().join("cache")).unwrap();
        // Three seconds of a 440 Hz tone, as the recorder writes it.
        let path = dir.path().join("Meeting.wav");
        let mut w = WavWriter::create(&path).unwrap();
        let mut pcm = vec![];
        for i in 0..RATE * 3 { let s = ((i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 8000.0) as i16; for _ in 0..CHANNELS { pcm.extend_from_slice(&s.to_le_bytes()); } }
        w.write(&pcm).unwrap();
        let wav = w.finish().unwrap();
        let wav_size = std::fs::metadata(&wav).unwrap().len();
        let opus = compress_file(&ffmpeg, &wav).unwrap();
        let opus_size = std::fs::metadata(&opus).unwrap().len();
        assert!(!wav.exists(), "the WAV is gone once the Opus file is there");
        assert!(opus_size * 20 < wav_size, "much smaller: {opus_size} vs {wav_size}");
        assert_eq!(audio_of(dir.path(), "Meeting"), Some(opus));
        // A broken input keeps what there is.
        let bad = dir.path().join("Bad.wav"); std::fs::write(&bad, b"not audio").unwrap();
        assert!(compress_file(&ffmpeg, &bad).is_err() && bad.exists() && !dir.path().join("Bad.opus").exists());
    }
    #[test]
    #[cfg(win)]
    fn this_pc_reports_its_build() { assert!(windows_build() > 10000); }
    #[test]
    fn a_call_can_reconnect_without_splitting_the_recording() {
        use CallWindow::*;
        let mut timer = CallInterruption::default();
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        for (state, time, sound, stop) in [(Active,0,0,false),(Reconnecting,2,0,false),(Active,59,0,false),
            (Reconnecting,61,0,false),(Reconnecting,120,0,false),(Reconnecting,121,0,true),
            (Missing,122,0,false),(Missing,3722,0,false),(Active,7322,0,false),
            (Ended,7400,0,false),(Ended,7430,7410,false),(Ended,7440,7410,true)] {
            assert_eq!(timer.stop_reason(state,at(time),at(sound)).is_some(),stop);
        }
        let state = |titles: &[&str]| call_state(titles.iter().map(|s|s.to_string()).collect::<Vec<_>>().iter(), &["google meet"], true);
        assert_eq!(state(&["Reconnecting – Google Meet"]), Reconnecting);
        assert_eq!(state(&["Koneksi terputus – Google Meet"]), Reconnecting);
        assert_eq!(state(&["Waiting for the host"]), Missing);
        assert_eq!(state(&["Google Meet – Waiting for others"]), Active);
        assert_eq!(state(&["Meeting ended – Google Meet"]), Ended);
        assert_eq!(state(&["Reconnecting - Other tab"]), Missing);
        assert_eq!(state(&["Reconnecting – Google Meet", "Google Meet – Standup"]), Active);
    }
    #[cfg(win)]
    #[test]
    #[ignore = "uses an isolated Windows desktop runtime"]
    fn startup_recovers_interrupted_meeting_without_opening_history() {
        let profile = tempfile::Builder::new().prefix("sora-recovery-").tempdir_in(std::env::var_os("APPDATA").unwrap()).unwrap();
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = profile.path().file_name().unwrap().to_str().unwrap().into();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let handle = app.handle();
        assert_eq!(handle.path().app_data_dir().unwrap(), profile.path());
        let recordings = tempfile::tempdir().unwrap();
        save_settings(handle,&Settings {folder: recordings.path().to_string_lossy().into(), ..Default::default()});
        app.manage(crate::desktop::Preferences {feature_meeting:true, ..Default::default()});
        let dir = recordings.path().join("Call");
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let wav = dir.join("Call.wav");
        let meta = Meta {id:"Call".into(), ..Default::default()};
        let info = artifact(&wav,"Call","json");
        std::fs::write(&info,serde_json::to_vec(&meta).unwrap()).unwrap();
        let mut writer = WavWriter::create(&wav).unwrap();
        writer.write(&[3; 48]).unwrap();
        drop(writer);
        let other = recordings.path().join("Other.wav.part");
        std::fs::write(&other,[0;44]).unwrap();
        recover_on_start(handle);
        let _ = (wav, info);
        // Repaired, then sealed: the plain folder goes and the recording opens from the vault.
        let deadline = Instant::now() + Duration::from_secs(5);
        while dir.exists() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(20));
        }
        assert!(note_read(handle, "Call", "json").and_then(|b| serde_json::from_slice::<Meta>(&b).ok()).is_some_and(|m| m.recovered));
        assert_eq!(&sound_read(handle, "Call", false).unwrap()[44..], &[3;48]);
        assert!(other.exists());
        assert_eq!(meeting_state()["state"], "idle");
        let _ = std::fs::remove_dir_all(handle.path().app_local_data_dir().unwrap());
    }
    /// The whole life of an encrypted recording with a real app profile: an older plain recording is sealed and shredded,
    /// read, renamed and shared without a plain copy in the recordings folder, worked on, sealed again, deleted.
    #[cfg(win)]
    #[test]
    #[ignore = "uses an isolated Windows desktop runtime"]
    fn recordings_stay_encrypted_from_migration_to_delete() {
        let profile = tempfile::Builder::new().prefix("sora-vault-").tempdir_in(std::env::var_os("APPDATA").unwrap()).unwrap();
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = profile.path().file_name().unwrap().to_str().unwrap().into();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let handle = app.handle().clone();
        let recordings = tempfile::tempdir().unwrap();
        save_settings(&handle, &Settings { folder: recordings.path().to_string_lossy().into(), ..Default::default() });
        app.manage(crate::desktop::Preferences { feature_meeting: true, ..Default::default() });
        let no_plain = |what: &str| for (rel, p) in vault::files_under(recordings.path()) {
            let bytes = std::fs::read(&p).unwrap();
            assert!(!bytes.windows(6).any(|w| w == b"secret" || w == b"Weekly"), "{what}: plain text in {rel}");
        };
        // An older Sora's plain recording.
        let old = recordings.path().join("Old");
        std::fs::create_dir_all(old.join("data")).unwrap();
        // One second of a real tone, so the shared copy can be made with FFmpeg.
        let mut sound = wav_header(RATE * BLOCK, RATE, CHANNELS, BITS).to_vec();
        for i in 0..RATE { let v = ((i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 8000.0) as i16; for _ in 0..2 { sound.extend_from_slice(&v.to_le_bytes()); } }
        std::fs::write(old.join("Old.wav"), &sound).unwrap();
        let meta = Meta { id: "Old".into(), title: "Weekly sync".into(), started: 5, ..Default::default() };
        std::fs::write(old.join("data/meeting.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
        let t = crate::local_ai::Transcript { id: "Old".into(), segments: vec![crate::local_ai::Segment { id: "seg-1".into(), start: 1.0, end: 3.0, text: "secret plan".into(), speaker: "me".into() }], ..Default::default() };
        std::fs::write(old.join("data/transcript.json"), serde_json::to_vec(&t).unwrap()).unwrap();
        std::fs::write(old.join("data/summary.json"), serde_json::to_vec(&json!({ "model": "x", "summary": { "overview": "secret overview", "topics": [], "decisions": [], "actionItems": [], "openQuestions": [] } })).unwrap()).unwrap();
        std::fs::write(old.join("Transkrip.txt"), b"secret plan").unwrap();

        let listed = list(&handle).unwrap();
        assert!(!old.exists(), "the plain folder is shredded");
        no_plain("after migration");
        let item = &listed["items"][0];
        assert_eq!((item["meta"]["id"].as_str(), item["encrypted"].as_bool(), item["transcript"].as_bool(), item["summary"].as_bool()), (Some("Old"), Some(true), Some(true), Some(true)));
        assert_eq!(sound_read(&handle, "Old", false).unwrap(), sound);
        assert!(String::from_utf8(note_read(&handle, "Old", "transcript.json").unwrap()).unwrap().contains("secret plan"));

        meeting_rename(handle.clone(), "Old".into(), "Weekly 2".into()).unwrap();
        assert_eq!(title_of(&handle, "Old"), "Weekly 2");
        crate::local_ai::ai_speaker_name(handle.clone(), "Old".into(), "p1".into(), "Budi".into()).unwrap_err();
        no_plain("after edits");

        // Worked on: plain only in the local work folder, sealed again once let go.
        let work = work_root(&handle).join("Old");
        {
            let _hold = checkout(&handle, "Old").unwrap();
            assert!(work.join("Old.wav").is_file() && work.join("data/transcript.json").is_file());
            std::fs::write(work.join("data/summary.json"), serde_json::to_vec(&json!({ "model": "y", "summary": { "overview": "new secret", "topics": [], "decisions": [], "actionItems": [], "openQuestions": [] } })).unwrap()).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while work.exists() { assert!(Instant::now() < deadline, "sealed again"); thread::sleep(Duration::from_millis(50)); }
        no_plain("after work");
        assert!(String::from_utf8(note_read(&handle, "Old", "summary.json").unwrap()).unwrap().contains("new secret"));

        // A shared copy with a password: only the ZIP, outside the recordings folder.
        let shared = share::share(&handle, "Old", &["summary".into(), "transcript".into()], Some("correct horse")).unwrap();
        let name = shared["files"][0]["name"].as_str().unwrap().to_string();
        let zip_path = shared_folder(&handle).unwrap().join(&name);
        let mut z = zip::ZipArchive::new(std::fs::File::open(&zip_path).unwrap()).unwrap();
        let mut pdf = vec![];
        std::io::Read::read_to_end(&mut z.by_name_decrypt("summary.pdf", b"correct horse").unwrap(), &mut pdf).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        drop(z);
        std::fs::remove_file(&zip_path).unwrap();
        // The sound with a password: the real M4A is inside, not a hollow file.
        let shared = share::share(&handle, "Old", &["audio".into()], Some("correct horse")).unwrap();
        let zip_path = shared_folder(&handle).unwrap().join(shared["files"][0]["name"].as_str().unwrap());
        let mut z = zip::ZipArchive::new(std::fs::File::open(&zip_path).unwrap()).unwrap();
        let mut sound_back = vec![];
        std::io::Read::read_to_end(&mut z.by_name_decrypt("meeting.m4a", b"correct horse").unwrap(), &mut sound_back).unwrap();
        assert_eq!(&sound_back[4..8], b"ftyp");
        drop(z);
        std::fs::remove_file(&zip_path).unwrap();
        assert!(share::share(&handle, "Old", &["summary".into()], Some("short")).is_err());
        // Without a password: a sound any phone plays.
        let shared = share::share(&handle, "Old", &["audio".into()], None).unwrap();
        let m4a = shared_folder(&handle).unwrap().join(shared["files"][0]["name"].as_str().unwrap());
        assert!(m4a.to_string_lossy().ends_with(".m4a"));
        assert_eq!(&std::fs::read(&m4a).unwrap()[4..8], b"ftyp");
        std::fs::remove_file(&m4a).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while work.exists() { assert!(Instant::now() < deadline, "sealed again after the copy"); thread::sleep(Duration::from_millis(50)); }
        assert!(std::fs::read_dir(work_root(&handle)).unwrap().count() == 0, "no plain leftovers");
        assert!(std::fs::read_dir(share_temp(&handle).unwrap()).unwrap().count() == 0, "no plain share leftovers");

        // A list refresh while a copy is being made must leave its temporary files alone.
        let scratch = work_root(&handle).join(".tmpShare");
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::write(scratch.join("meeting.m4a"), b"sound in progress").unwrap();
        let folders = std::fs::read_dir(recordings.path()).unwrap().count();
        list(&handle).unwrap();
        assert_eq!(std::fs::read(scratch.join("meeting.m4a")).unwrap(), b"sound in progress");
        assert_eq!(std::fs::read_dir(recordings.path()).unwrap().count(), folders, "nothing sealed that is no recording");
        std::fs::remove_dir_all(&scratch).unwrap();

        meeting_delete(handle.clone(), "Old".into()).unwrap();
        assert_eq!(std::fs::read_dir(recordings.path()).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(handle.path().app_local_data_dir().unwrap());
    }
    /// Real capture on this PC (needs sound): plays a Windows sound in a child process and records only that process.
    #[test]
    #[ignore]
    fn records_one_process_tree() {
        assert!(loopback_supported());
        let mut child = std::process::Command::new("powershell").args(["-NoProfile", "-Command", "$p=New-Object Media.SoundPlayer 'C:\\Windows\\Media\\Alarm01.wav'; $p.PlaySync(); $p.PlaySync()"]).spawn().unwrap();
        thread::sleep(Duration::from_millis(1500));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.wav");
        let live = Arc::new(Live { stop: AtomicBool::new(false), paused: AtomicBool::new(false), level: AtomicU32::new(0), mic_level: AtomicU32::new(0), recorded_ms: AtomicU64::new(0), error: Mutex::new(String::new()) });
        let (tx, rx) = mpsc::channel();
        let (l2, p2) = (live.clone(), path.clone());
        let pid = child.id();
        let t = thread::spawn(move || run_capture(Source::Process(pid), p2, l2, tx, false));
        let t0 = Instant::now();
        rx.recv().unwrap().unwrap();
        println!("ready after {:?}", t0.elapsed());
        thread::sleep(Duration::from_secs(4));
        live.stop.store(true, Ordering::SeqCst);
        let t1 = Instant::now();
        let out = t.join().unwrap().unwrap();
        println!("stopped after {:?}, recorded_ms {}", t1.elapsed(), live.recorded_ms.load(Ordering::SeqCst));
        let _ = child.kill();
        let b = std::fs::read(out).unwrap();
        let peak = b[44..].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs()).max().unwrap_or(0);
        println!("bytes {} peak {peak}", b.len());
        assert!(b.len() > 44 + 48_000 * 4 * 3, "about 4 s on disk");
        assert!(peak > 500, "the child's sound was captured");
    }
    /// Isolation on this PC: while one process plays a sound, recording a different (silent) process tree stays silent.
    #[test]
    #[ignore]
    fn another_process_stays_out() {
        let mut noisy = std::process::Command::new("powershell").args(["-NoProfile", "-Command", "$p=New-Object Media.SoundPlayer 'C:\\Windows\\Media\\Ring01.wav'; $p.PlaySync(); $p.PlaySync()"]).spawn().unwrap();
        let mut quiet = std::process::Command::new("ping").args(["-n", "8", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        thread::sleep(Duration::from_millis(1500));
        let dir = tempfile::tempdir().unwrap();
        let rec = |pid: u32, name: &str| {
            let live = Arc::new(Live { stop: AtomicBool::new(false), paused: AtomicBool::new(false), level: AtomicU32::new(0), mic_level: AtomicU32::new(0), recorded_ms: AtomicU64::new(0), error: Mutex::new(String::new()) });
            let (tx, rx) = mpsc::channel();
            let (l2, p2) = (live.clone(), dir.path().join(name));
            let t = thread::spawn(move || run_capture(Source::Process(pid), p2, l2, tx, false));
            rx.recv().unwrap().unwrap();
            (live, t)
        };
        let (a, ta) = rec(noisy.id(), "noisy.wav");
        let (b, tb) = rec(quiet.id(), "quiet.wav");
        thread::sleep(Duration::from_secs(3));
        a.stop.store(true, Ordering::SeqCst); b.stop.store(true, Ordering::SeqCst);
        let peak = |p: PathBuf| { let d = std::fs::read(p).unwrap(); d[44..].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs()).max().unwrap_or(0) };
        let (pa, pb) = (peak(ta.join().unwrap().unwrap()), peak(tb.join().unwrap().unwrap()));
        let _ = noisy.kill(); let _ = quiet.kill();
        println!("noisy peak {pa}, quiet peak {pb}");
        assert!(pa > 500, "the playing process is heard");
        assert!(pb < 50, "the other process's recording holds none of that sound");
    }
}