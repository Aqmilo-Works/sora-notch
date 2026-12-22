//! What the mascot notices: the song or film playing now, a game, the weather, an overloaded PC and a PC nobody uses.
//! One thread looks every LOOK_EVERY and keeps the answer in WORLD; what is switched off in Settings → Mascot is never
//! looked at. Nothing is sent anywhere, except the weather's coordinates to Open-Meteo (as the weather widget does).
use std::{path::PathBuf, sync::{Arc, Mutex}, time::{Duration, Instant}};
use base64::Engine;
use windows::{core::{w, PCWSTR, PWSTR}, Win32::{Foundation::*, Globalization::*, System::{Registry::*, SystemInformation::{GetLocalTime, GetTickCount}, Threading::*}, UI::{Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}, WindowsAndMessaging::*}}};
use crate::media_kind::{busiest, kind, Kind};

const LOOK_EVERY: Duration = Duration::from_millis(1500);
const WEATHER_EVERY: Duration = Duration::from_secs(30 * 60);
/// Overloaded: the processor at 90% or more for 30 s, until it falls under 75%.
const BUSY: (f64, f64, f64) = (90.0, 75.0, 30.0);
/// A game left behind other windows this long is not being played any more.
const GAME_AWAY: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sky { Sun, Partly, Cloud, Rain, Moon }
#[derive(Clone, Debug, Default)]
pub struct Media { pub film: bool, pub title: String, pub artist: String, /** Position and length (s), and when they were read. */ pub time: Option<(f64, f64, Instant)> }
impl Media {
    /// How much is over (0 to 1), and the seconds left; None when the player does not tell.
    pub fn progress(&self) -> Option<(f64, f64)> {
        let (at, long, read) = self.time.filter(|t| t.1 > 0.0)?;
        let at = (at + read.elapsed().as_secs_f64()).clamp(0.0, long);
        Some((at / long, long - at))
    }
}
#[derive(Clone, Debug)]
pub struct Game { pub name: String, pub since: Instant }
/// A song's cover, as the player gives it (jpeg or png).
pub struct Cover { pub song: u64, pub bytes: Vec<u8> }
#[derive(Clone, Default)]
pub struct World {
    pub hour: u32, /** "11:42" and "Sat, 20 Dec", as Windows writes them. */ pub time: String, pub date: String,
    /// An id for the title now playing (0: nothing).
    pub song: u64, pub media: Option<Media>, pub cover: Option<Arc<Cover>>, pub game: Option<Game>,
    pub weather: Option<(i32, Sky)>, pub overload: bool, /** Nobody has touched the PC for as long as Settings says. */ pub unused: bool,
}
static WORLD: Mutex<Option<Arc<World>>> = Mutex::new(None);
pub fn world() -> Arc<World> { WORLD.lock().ok().and_then(|w| w.clone()).unwrap_or_default() }

// ---------------------------------------------------------------- the weather
/// Where the weather widget looks, kept for the next start; and the last answer.
static PLACE: Mutex<Option<(f64, f64)>> = Mutex::new(None);
static WEATHER: Mutex<Option<(i32, Sky, Instant)>> = Mutex::new(None);
/// WMO weather codes, as ui/logic.js reads them.
fn sky(code: i64, day: bool) -> Sky {
    match code { 0 | 1 => if day { Sky::Sun } else { Sky::Moon }, 2 if day => Sky::Partly, 51..=67 | 80..=82 | 95.. => Sky::Rain, _ => Sky::Cloud }
}
/// The weather for a place has come in (the weather widget's, or this file's own).
pub fn weather_seen(place: (f64, f64), answer: &serde_json::Value) {
    let now = &answer["current"];
    let (Some(t), Some(code)) = (now["temperature_2m"].as_f64(), now["weather_code"].as_i64()) else { return };
    if let Ok(mut w) = WEATHER.lock() { *w = Some((t.round() as i32, sky(code, now["is_day"].as_i64() != Some(0)), Instant::now())); }
    let new = PLACE.lock().map(|mut p| p.replace(place) != Some(place)).unwrap_or(false);
    if let (true, Some(file)) = (new, place_file()) { let _ = std::fs::write(file, serde_json::to_vec(&place).unwrap_or_default()); }
}
fn place_file() -> Option<PathBuf> { use tauri::Manager; super::APP.get()?.path().app_data_dir().ok().map(|d| d.join("mascot-weather.json")) }

// ---------------------------------------------------------------- Windows
fn text(buf: &[u16]) -> String { String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]).trim().to_string() }
fn clock() -> (u32, String, String) {
    unsafe {
        let mut buf = [0u16; 64];
        GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, None, PCWSTR::null(), Some(&mut buf));
        let time = text(&buf);
        let mut buf = [0u16; 64];
        GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), None, w!("ddd, d MMM"), Some(&mut buf), PCWSTR::null());
        (GetLocalTime().wHour as u32, time, text(&buf))
    }
}
/// Seconds since the keyboard or the mouse was last used.
fn untouched() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut i) }.as_bool() { unsafe { GetTickCount() }.wrapping_sub(i.dwTime) / 1000 } else { 0 }
}
/// A running program's file, None once it has ended.
fn program(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut len, mut code) = ([0u16; 1024], 1024u32, 0u32);
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok() && GetExitCodeProcess(process, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(process);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}
/// The window in front: its program and its title (None for Sora itself).
fn front() -> Option<(u32, String, String)> {
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid == 0 || pid == std::process::id() { return None; }
        let mut buf = [0u16; 256];
        GetWindowTextW(window, &mut buf);
        Some((pid, program(pid)?, text(&buf)))
    }
}
/// Whether Windows itself knows this program as a game: the list its Game Bar and Game Mode keep.
fn known_game(path: &str) -> bool {
    unsafe {
        let mut list = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("System\\GameConfigStore\\Children"), 0, KEY_READ, &mut list) != ERROR_SUCCESS { return false; }
        let mut found = false;
        for i in 0.. {
            let (mut name, mut len) = ([0u16; 256], 256u32);
            if RegEnumKeyExW(list, i, PWSTR(name.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None) != ERROR_SUCCESS { break; }
            let name = PCWSTR(name.as_ptr());
            let (mut buf, mut size, mut kind, mut four) = ([0u16; 1024], 2048u32, 0u32, 4u32);
            let file = RegGetValueW(list, name, w!("MatchedExeFullPath"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) == ERROR_SUCCESS;
            let game = RegGetValueW(list, name, w!("Type"), RRF_RT_REG_DWORD, None, Some(&mut kind as *mut u32 as _), Some(&mut four)) == ERROR_SUCCESS && kind == 1;
            if file && game && text(&buf).eq_ignore_ascii_case(path) { found = true; break; }
        }
        let _ = RegCloseKey(list);
        found
    }
}
/// Started by Steam, but not games: Wallpaper Engine, SteamVR, Soundpad, Lossless Scaling, Borderless Gaming.
const STEAM_TOOLS: [u32; 5] = [431960, 250820, 629520, 993090, 388080];
/// A window's title as a game's name; the file's name when the title says nothing.
fn game_name(title: &str, path: &str) -> String {
    let title: String = title.chars().filter(|c| !matches!(c, '™' | '®' | '©')).collect();
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if !title.is_empty() && !title.contains(['\\', '/']) { return title; }
    let file = path.rsplit('\\').next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(s, _)| s).to_string()
}
/// How busy the processor was since the last call, in percent.
fn load(last: &mut Option<(u64, u64)>) -> Option<f64> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    // The kernel's time holds the idle time too.
    let now = (n(idle), n(kernel) + n(user));
    let before = last.replace(now)?;
    let all = now.1.checked_sub(before.1).filter(|d| *d > 0)?;
    Some(100.0 * (1.0 - now.0.saturating_sub(before.0) as f64 / all as f64))
}

// ---------------------------------------------------------------- looking
/// An id for a title: never one of the small numbers the mascot uses for its other topics.
fn song_id(source: &str, title: &str, artist: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    (source, title, artist).hash(&mut h);
    h.finish() | 1 << 32
}
#[derive(Default)]
struct Watch { gone: u32, cover_tries: u32, game: Option<(u32, String, Instant)>, judged: Option<(String, bool, Instant)>, cpu: Option<(u64, u64)>, hot: f64, asked: Option<Instant> }
impl Watch {
    fn media(&mut self, before: &World) -> (u64, Option<Media>, Option<Arc<Cover>>) {
        let playing = crate::platform::media_playing().unwrap_or_default();
        let windows = if playing.is_empty() { Vec::new() } else { super::browser_titles() };
        let kinds: Vec<Kind> = playing.iter().map(|[source, title, artist, album]| match kind(source, title, artist, album, &windows) { k => k }).collect();
        // Film and music at once: the film wins.
        let best = busiest(kinds.iter().copied());
        let Some(i) = kinds.iter().position(|k| *k == best && best != Kind::Other) else {
            // Between two songs there is nothing for a moment: that is not the end.
            self.gone += 1;
            return if self.gone < 2 { (before.song, before.media.clone(), before.cover.clone()) } else { (0, None, None) };
        };
        self.gone = 0;
        let [source, title, artist, _] = &playing[i];
        let song = song_id(source, title, artist);
        let mut media = Media { film: best == Kind::Film, title: title.clone(), artist: artist.clone(), time: None };
        let mut cover = before.cover.clone().filter(|c| c.song == song);
        if before.song != song { self.cover_tries = 0; }
        // The player tells the time and the cover for the session in front only. A cover may come a little after its song.
        let look = !media.film && cover.is_none() && self.cover_tries < 4;
        if look { self.cover_tries += 1; }
        if media.film || look {
            if let Ok(Some(now)) = crate::platform::media_read(look) {
                if now.title == *title {
                    media.time = Some((now.position, now.duration, Instant::now()));
                    if let Some(bytes) = now.artwork.and_then(|a| base64::engine::general_purpose::STANDARD.decode(a.split_once(',')?.1).ok()) { cover = Some(Arc::new(Cover { song, bytes })); }
                }
            }
        }
        (song, Some(media), cover)
    }
    fn game(&mut self, before: Option<&Game>) -> Option<Game> {
        if let Some((pid, path, title)) = front() {
            if let Some((_, _, seen)) = self.game.as_mut().filter(|g| g.0 == pid && before.is_some()) { *seen = Instant::now(); }
            else {
                let steam = crate::steam::steam_running();
                let by_steam = steam != 0 && !STEAM_TOOLS.contains(&steam) && path.to_lowercase().contains("\\steamapps\\common\\");
                // Windows may list a new game a moment after it starts: a "no" is asked again after a minute.
                let listed = match &self.judged { Some((p, game, at)) if *p == path && (*game || at.elapsed() < Duration::from_secs(60)) => *game, _ => { let game = known_game(&path); self.judged = Some((path.clone(), game, Instant::now())); game } };
                if by_steam || listed {
                    let name = by_steam.then(|| crate::steam::name_of(steam)).flatten().unwrap_or_else(|| game_name(&title, &path));
                    self.game = Some((pid, path, Instant::now()));
                    return Some(Game { name, since: Instant::now() });
                }
            }
        }
        // It goes on behind another window for a while, as long as it runs.
        let alive = self.game.as_ref().is_some_and(|(pid, path, seen)| seen.elapsed() < GAME_AWAY && program(*pid).as_deref() == Some(path));
        if !alive { self.game = None; }
        before.filter(|_| alive).cloned()
    }
    fn weather(&mut self) -> Option<(i32, Sky)> {
        let last = WEATHER.lock().ok().and_then(|w| *w);
        let old = last.is_none_or(|w| w.2.elapsed() > WEATHER_EVERY);
        let place = PLACE.lock().ok().and_then(|p| *p);
        if let (true, Some((lat, lon))) = (old && self.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(5 * 60)), place) {
            self.asked = Some(Instant::now());
            // The command hands its answer to weather_seen.
            tauri::async_runtime::spawn(async move { let _ = crate::weather(lat, lon).await; });
        }
        // A few hours without an answer (offline): better none than an old one.
        last.filter(|w| w.2.elapsed() < WEATHER_EVERY * 6).map(|w| (w.0, w.1))
    }
    fn overload(&mut self, before: bool) -> bool {
        let Some(now) = load(&mut self.cpu) else { return false };
        if now >= BUSY.0 { self.hot += LOOK_EVERY.as_secs_f64(); } else if !before { self.hot = 0.0; }
        if now < BUSY.1 { self.hot = 0.0; }
        self.hot >= BUSY.2
    }
}
pub fn start(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        if let Some(place) = place_file().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<(f64, f64)>(&b).ok()) { if let Ok(mut p) = PLACE.lock() { p.get_or_insert(place); } }
        let mut watch = Watch::default();
        loop {
            let want = crate::desktop::preferences(&app).mascot;
            let before = world();
            let (hour, time, date) = clock();
            let mut now = World { hour, time, date, unused: want.sleep > 0 && untouched() >= want.sleep * 60, ..Default::default() };
            (now.song, now.media, now.cover) = watch.media(&before);
            now.game = watch.game(before.game.as_ref());
            now.weather = watch.weather();
            now.overload = watch.overload(before.overload);
            if let Ok(mut w) = WORLD.lock() { *w = Some(Arc::new(now)); }
            std::thread::sleep(LOOK_EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weather_codes_become_the_right_icon() {
        assert_eq!([sky(0, true), sky(1, false), sky(2, true), sky(2, false), sky(3, true), sky(45, true)], [Sky::Sun, Sky::Moon, Sky::Partly, Sky::Cloud, Sky::Cloud, Sky::Cloud]);
        assert_eq!([sky(51, true), sky(65, true), sky(81, false), sky(96, true), sky(73, true)], [Sky::Rain, Sky::Rain, Sky::Rain, Sky::Rain, Sky::Cloud]);
    }
    #[test]
    fn a_game_is_called_by_its_title() {
        assert_eq!(game_name("  Tom Clancy’s  Game™ ", "C:\\g\\tc.exe"), "Tom Clancy’s Game");
        assert_eq!(game_name("", "E:\\Games\\GenshinImpact.exe"), "GenshinImpact");
        assert_eq!(game_name("C:\\g\\console.exe", "C:\\g\\console.exe"), "console");
    }
    #[test]
    fn it_reads_this_pc() {
        let (hour, time, date) = clock();
        assert!(hour < 24 && !time.is_empty() && !date.is_empty(), "{time} {date}");
        assert!(program(std::process::id()).is_some_and(|p| p.ends_with(".exe")) && !known_game("C:\\Windows\\explorer.exe"));
        let mut last = None;
        assert!(load(&mut last).is_none());
        std::thread::sleep(Duration::from_millis(60));
        assert!(load(&mut last).is_none_or(|l| (0.0..=100.0).contains(&l)));
    }
    #[test]
    fn a_film_tells_what_is_left() {
        let m = |time| Media { time, ..Default::default() };
        let (part, left) = m(Some((60.0, 240.0, Instant::now()))).progress().unwrap();
        assert!((part - 0.25).abs() < 0.01 && (left - 180.0).abs() < 1.0);
        assert!(m(Some((5.0, 0.0, Instant::now()))).progress().is_none() && m(None).progress().is_none());
        assert!(song_id("a", "b", "c") > 1000 && song_id("a", "b", "c") != song_id("a", "b", "d"));
    }
}
