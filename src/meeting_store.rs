//! Where a meeting's files live. The recordings folder holds them only encrypted (meeting_vault.rs), one folder per
//! recording with a name that says nothing. A recording is plain only while it is recorded or worked on (transcript,
//! summary, compression, a shared copy): then it sits in this account's local app data, never in the recordings
//! folder, and is sealed again and its plain files shredded as soon as nothing uses it. Small notes (title, transcript,
//! summary) are read and saved without unpacking the recording.
use super::*;
use super::vault::{self, Vault};

static KEY: Mutex<Option<Arc<Vault>>> = Mutex::new(None);
/// One lock for every move between plain and sealed form.
static LOCK: Mutex<()> = Mutex::new(());
/// Recordings something is working on right now (one entry per holder).
static BUSY: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The copy of the key that stays beside the recordings (still locked to this Windows account). A Store uninstall removes
/// Sora's data without asking Sora first, and installing again must still open them.
const SPARE_KEY: &str = "sora-recordings.key";
/// This account's recording key: from Sora's data, else brought back from the copy beside the recordings, else new.
// shortcut: with a custom recordings folder, a reinstall looks in Documents until the folder is chosen again, and keeps the
// key it made there; choose between keys per folder if anyone hits this.
fn recording_key(file: &Path, folder: &Path) -> Result<Vec<u8>, String> {
    let spare = folder.join(SPARE_KEY);
    if !file.is_file() && spare.is_file() {
        // Tried on a copy: sealed::key may rewrite what it reads, and a copy from another PC must stay as it is.
        let trial = file.with_extension("restore");
        if std::fs::copy(&spare, &trial).is_ok() && crate::sealed::key(&trial).is_ok() { let _ = std::fs::rename(&trial, file); }
        let _ = std::fs::remove_file(&trial);
    }
    let key = crate::sealed::key(file)?;
    if !spare.is_file() && std::fs::create_dir_all(folder).is_ok() {
        if let Err(e) = std::fs::copy(file, &spare) { eprintln!("Sora meeting: no spare key beside the recordings: {e}"); }
    }
    Ok(key)
}
/// The vault with this account's recording key, made on first use (sealed.rs).
pub(crate) fn vault_of(app: &AppHandle) -> Result<Arc<Vault>, String> {
    let mut slot = KEY.lock().map_err(|e| e.to_string())?;
    let file = app.path().app_data_dir().map_err(|e| e.to_string())?.join("meeting.key");
    if let Some(v) = slot.as_ref() {
        // The recordings folder may have been changed since: its copy goes with it.
        let _ = recording_key(&file, &folder(app));
        return Ok(v.clone());
    }
    let key = recording_key(&file, &folder(app)).map_err(|e| format!("Sora could not unlock the key for recordings: {e}"))?;
    let v = Arc::new(Vault::new(&key)?);
    *slot = Some(v.clone());
    Ok(v)
}
/// Plain recordings while they are worked on: this account's local app data (not synced, not in the recordings folder).
pub fn work_root(app: &AppHandle) -> PathBuf {
    let dir = app.path().app_local_data_dir().unwrap_or_else(|_| std::env::temp_dir()).join("meeting-work");
    let _ = std::fs::create_dir_all(&dir);
    dir
}
fn vault_dir(app: &AppHandle, v: &Vault, id: &str) -> PathBuf { folder(app).join(v.folder_name(id)) }
fn valid_id(id: &str) -> bool { !id.is_empty() && !id.contains(['\\', '/', ':']) && !id.contains("..") }

/// Keeps a recording plain while held; when the last holder lets go, it is sealed again.
pub(crate) struct Hold { app: AppHandle, id: String }
impl Hold {
    pub(crate) fn new(app: &AppHandle, id: &str) -> Self {
        if let Ok(mut b) = BUSY.lock() { b.push(id.to_string()); }
        Self { app: app.clone(), id: id.to_string() }
    }
}
impl Drop for Hold {
    fn drop(&mut self) {
        let last = BUSY.lock().map_or(false, |mut b| { if let Some(i) = b.iter().position(|x| x == &self.id) { b.remove(i); } !b.contains(&self.id) });
        if last { let (app, id) = (self.app.clone(), self.id.clone()); thread::spawn(move || settle(&app, &id)); }
    }
}
/// Whether something holds this recording plain right now (a shared copy being made).
pub(crate) fn busy(id: &str) -> bool { BUSY.lock().map_or(true, |b| b.iter().any(|x| x == id)) }
fn in_use(id: &str) -> bool {
    CURRENT.lock().map_or(true, |c| c.as_ref().is_some_and(|r| r.meta.id == id))
        || QUEUED.lock().map_or(true, |q| q.iter().any(|x| x == id))
        || BUSY.lock().map_or(true, |b| b.iter().any(|x| x == id))
        || crate::local_ai::processing(id)
}
/// Seals a recording that nothing uses any more.
pub(crate) fn settle(app: &AppHandle, id: &str) {
    let Ok(_files) = CAPTURE_FILES.lock() else { return };
    settle_locked(app, id);
}
fn settle_locked(app: &AppHandle, id: &str) {
    if in_use(id) { return; }
    let Ok(_lock) = LOCK.lock() else { return };
    let dir = work_root(app).join(id);
    // Only a recording (it has its data folder) is sealed; anything else there is not ours to shred.
    if !dir.join("data").is_dir() { return; }
    match seal_work(app, id, &dir) {
        Ok(()) => { let _ = app.emit("meeting-history", ()); }
        Err(e) => eprintln!("Sora meeting: could not encrypt {id}: {e}"),
    }
}
fn seal_work(app: &AppHandle, id: &str, dir: &Path) -> Result<(), String> {
    let files = vault::files_under(dir);
    if files.iter().any(|(rel, _)| rel.ends_with(".wav.part")) { return Err("still being written".into()); }
    let v = vault_of(app)?;
    let kept: Vec<(String, PathBuf)> = files.into_iter().filter_map(|(rel, p)| canonical(id, &rel).map(|r| (r, p))).collect();
    store_files(&v, &vault_dir(app, &v, id), &kept)?;
    vault::shred_dir(dir);
    Ok(())
}

/// The name a file keeps in the vault, None for files not kept: temporary files and the readable copies
/// (Transkrip.txt, Notulen.md) that are made again from the notes (pure; tested).
pub(crate) fn canonical(id: &str, rel: &str) -> Option<String> {
    let name = rel.rsplit('/').next()?;
    if [".tmp", ".part", ".opening"].iter().any(|x| name.ends_with(x)) || name.starts_with(".tmp") || rel == "Transkrip.txt" || rel == "Notulen.md" { return None; }
    if let Some(rest) = rel.strip_prefix("data/") {
        if rest == format!("{id}.json") { return Some("data/meeting.json".into()); }
        if let Some(s) = rest.strip_prefix(&format!("{id}.")) { return Some(format!("data/{s}")); }
    }
    Some(rel.to_string())
}
/// Seals `files` into a recording's vault folder, opens each again to check it, then removes what is no longer there
/// (a WAV that became Opus). Nothing plain is removed here (pure file work; tested).
pub(crate) fn store_files(v: &Vault, dir: &Path, files: &[(String, PathBuf)]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut kept = HashSet::new();
    for (rel, src) in files {
        let name = v.file_name(rel);
        let dst = dir.join(&name);
        let sum = v.seal_file(rel, src, &dst)?;
        let (back, check) = v.open_to(&dst, &mut std::io::sink())?;
        if &back != rel || check != sum { return Err(format!("{rel} did not read back the same")); }
        kept.insert(name);
    }
    for e in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !kept.contains(&name) && (name.ends_with(&format!(".{}", vault::EXT)) || name.ends_with(".part")) { let _ = std::fs::remove_file(e.path()); }
    }
    Ok(())
}
fn safe_rel(rel: &str) -> bool { !rel.is_empty() && rel.split('/').all(|c| !c.is_empty() && c != "." && c != ".." && !c.contains([':', '\\'])) }
/// Opens a recording's vault folder into `work` (pure file work; tested).
pub(crate) fn unpack(v: &Vault, dir: &Path, work: &Path) -> Result<(), String> {
    for e in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some(vault::EXT) { continue; }
        let rel = v.rel_of(&p).filter(|r| safe_rel(r)).ok_or(if cfg!(win) { "A recording file is damaged or belongs to another PC." } else { "A recording file is damaged or belongs to another Mac." })?;
        let dst = work.join(&rel);
        if let Some(parent) = dst.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        v.open_file(&p, &dst)?;
    }
    Ok(())
}

/// Makes a sealed recording plain for work (a transcript, a summary, a shared copy) until the Hold is dropped.
pub(crate) fn checkout(app: &AppHandle, id: &str) -> Result<Hold, String> {
    if !valid_id(id) { return Err("That recording is gone.".into()); }
    let hold = Hold::new(app, id);
    let _lock = LOCK.lock().map_err(|e| e.to_string())?;
    let work = work_root(app).join(id);
    if work.is_dir() { return Ok(hold); }
    let v = vault_of(app)?;
    let dir = vault_dir(app, &v, id);
    if !dir.is_dir() { return Err("That recording is gone.".into()); }
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    if let Err(e) = unpack(&v, &dir, &work) { vault::shred_dir(&work); return Err(e); }
    Ok(hold)
}

fn note_rel(suffix: &str) -> String { if suffix == "json" { "data/meeting.json".into() } else { format!("data/{suffix}") } }
/// One of a recording's notes (suffix as in `artifact`): from its plain copy while it is worked on, else decrypted
/// in memory.
pub(crate) fn note_read(app: &AppHandle, id: &str, suffix: &str) -> Option<Vec<u8>> {
    if !valid_id(id) { return None; }
    let _lock = LOCK.lock().ok()?;
    if let Some((wav, _)) = files_of(app, id) { return std::fs::read(artifact(&wav, id, suffix)).ok(); }
    let v = vault_of(app).ok()?;
    v.open_bytes(&vault_dir(app, &v, id).join(v.file_name(&note_rel(suffix)))).ok().map(|x| x.1)
}
pub(crate) fn note_write(app: &AppHandle, id: &str, suffix: &str, bytes: &[u8]) -> Result<(), String> {
    if !valid_id(id) { return Err("That recording is gone.".into()); }
    let _lock = LOCK.lock().map_err(|e| e.to_string())?;
    if let Some((wav, _)) = files_of(app, id) { return crate::local_ai::atomic_save(&artifact(&wav, id, suffix), bytes); }
    let v = vault_of(app)?;
    let dir = vault_dir(app, &v, id);
    if !dir.is_dir() { return Err("That recording is gone.".into()); }
    v.seal_bytes(&note_rel(suffix), bytes, &dir.join(v.file_name(&note_rel(suffix))))
}
fn sound_names(id: &str, mic: bool) -> [String; 3] {
    if mic { ["Mikrofon.opus".into(), format!("{id} (mic).opus"), format!("{id} (mic).wav")] } else { ["Rekaman.opus".into(), format!("{id}.opus"), format!("{id}.wav")] }
}
/// The sealed file of a recording's sound, if it has one.
fn sealed_sound(app: &AppHandle, v: &Vault, id: &str, mic: bool) -> Option<PathBuf> {
    let dir = vault_dir(app, v, id);
    sound_names(id, mic).iter().map(|n| dir.join(v.file_name(n))).find(|p| p.is_file())
}
/// A recording's sound (the meeting's track, or with `mic` yours) as bytes for the panel's player.
pub(crate) fn sound_read(app: &AppHandle, id: &str, mic: bool) -> Result<Vec<u8>, String> {
    if !valid_id(id) { return Err("That recording is gone.".into()); }
    let _lock = LOCK.lock().map_err(|e| e.to_string())?;
    let too_big = |n: u64| if n > 200 << 20 { Err("Too long to play here.".to_string()) } else { Ok(()) };
    if let Some((audio, _)) = files_of(app, id) {
        let path = if mic { audio_of(audio.parent().unwrap_or(Path::new(".")), &format!("{id} (mic)")).ok_or("No microphone track.")? } else { audio };
        too_big(std::fs::metadata(&path).map_or(0, |m| m.len()))?;
        return std::fs::read(path).map_err(|e| e.to_string());
    }
    let v = vault_of(app)?;
    let p = sealed_sound(app, &v, id, mic).ok_or(if mic { "No microphone track." } else { "That recording is gone." })?;
    too_big(std::fs::metadata(&p).map_or(0, |m| m.len()))?;
    v.open_bytes(&p).map(|x| x.1)
}
/// Deletes a recording: its plain working copy (shredded) and its sealed files.
pub(crate) fn forget(app: &AppHandle, id: &str) -> Result<(), String> {
    if !valid_id(id) { return Err("That recording is gone.".into()); }
    let _lock = LOCK.lock().map_err(|e| e.to_string())?;
    let work = work_root(app).join(id);
    if work.is_dir() { vault::shred_dir(&work); }
    let v = vault_of(app)?;
    let dir = vault_dir(app, &v, id);
    if dir.is_dir() { std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?; }
    Ok(())
}
/// Whether a recording of this id exists in either form.
pub(crate) fn taken(app: &AppHandle, id: &str) -> bool {
    work_root(app).join(id).exists() || vault_of(app).is_ok_and(|v| vault_dir(app, &v, id).exists())
}

/// The sealed recordings for the list: their notes, without unpacking their sound.
pub(crate) fn sealed_items(app: &AppHandle) -> Vec<Item> {
    let Ok(v) = vault_of(app) else { return vec![] };
    let Ok(list) = std::fs::read_dir(folder(app)) else { return vec![] };
    let mut out = vec![];
    for e in list.flatten() {
        let dir = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if !dir.is_dir() || name.len() != 24 || !name.chars().all(|c| c.is_ascii_hexdigit()) { continue; }
        let Ok((_, bytes)) = v.open_bytes(&dir.join(v.file_name("data/meeting.json"))) else { continue };
        let Ok(meta) = serde_json::from_slice::<Meta>(&bytes) else { continue };
        if !valid_id(&meta.id) || v.folder_name(&meta.id) != name || work_root(app).join(&meta.id).is_dir() { continue; }
        let has = |rel: &str| dir.join(v.file_name(rel)).is_file();
        let size = sealed_sound(app, &v, &meta.id, false).and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len());
        out.push(Item { size, mic: sealed_sound(app, &v, &meta.id, true).is_some(), transcript: has("data/transcript.json"), summary: has("data/summary.json"), encrypted: true, meta });
    }
    out
}

/// Seals every plain recording nothing uses (left by a crash, or done being worked on). Runs with CAPTURE_FILES held.
pub(super) fn settle_all(app: &AppHandle) {
    let Ok(list) = std::fs::read_dir(work_root(app)) else { return };
    for e in list.flatten() {
        if e.path().is_dir() { if let Some(id) = e.file_name().to_str() { settle_locked(app, id); } }
    }
}
/// Recordings an older Sora left plain in the recordings folder: sealed, checked, then their plain files shredded.
/// Only files Sora made are touched (a recording folder with its data folder, or a sound with its metadata file).
pub(super) fn migrate_plain(app: &AppHandle) {
    let root = folder(app);
    let Ok(v) = vault_of(app) else { return };
    let Ok(_lock) = LOCK.lock() else { return };
    let Ok(list) = std::fs::read_dir(&root) else { return };
    for e in list.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(dir) = meeting_folder(&root, &name) {
            let files = vault::files_under(&dir);
            if files.iter().any(|(rel, _)| rel.ends_with(".wav.part")) || audio_of(&dir, &name).is_none() { continue; }
            let kept: Vec<(String, PathBuf)> = files.into_iter().filter_map(|(rel, p)| canonical(&name, &rel).map(|r| (r, p))).collect();
            match store_files(&v, &vault_dir(app, &v, &name), &kept) { Ok(()) => vault::shred_dir(&dir), Err(err) => eprintln!("Sora meeting: could not encrypt {name}: {err}") }
            continue;
        }
        // An older flat recording: <id>.opus (or .wav) with <id>.json beside it.
        let p = e.path();
        let Some(id) = name.strip_suffix(".json").filter(|s| !s.contains('.') || !s.ends_with(".transcript") && !s.ends_with(".summary")) else { continue };
        if !p.is_file() || id.ends_with(" (mic)") || !valid_id(id) { continue; }
        let Some(meta) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Meta>(&b).ok()) else { continue };
        let Some(sound) = audio_of(&root, id) else { continue };
        if part_path(&root.join(format!("{id}.wav"))).exists() { continue; }
        let meta = Meta { id: id.to_string(), ..meta };
        let meta_file = root.join(format!("{id}.meta.tmp"));
        if std::fs::write(&meta_file, serde_json::to_vec_pretty(&meta).unwrap_or_default()).is_err() { continue; }
        let mut files = vec![(file_name(&sound), sound.clone()), ("data/meeting.json".to_string(), meta_file.clone())];
        if let Some(mic) = audio_of(&root, &format!("{id} (mic)")) { files.push((file_name(&mic), mic)); }
        for kind in ["transcript", "summary"] { let f = root.join(format!("{id}.{kind}.json")); if f.is_file() { files.push((format!("data/{kind}.json"), f)); } }
        match store_files(&v, &vault_dir(app, &v, id), &files) {
            Ok(()) => {
                for (_, f) in &files { vault::shred(f); }
                for extra in [format!("{id}.wav"), format!("{id}.opus"), format!("{id}.16k.wav"), format!("{id}.progress.json"), format!("{id}.summary-progress.json")] { let f = root.join(extra); if f.is_file() { vault::shred(&f); } }
            }
            Err(err) => { vault::shred(&meta_file); eprintln!("Sora meeting: could not encrypt {id}: {err}"); }
        }
    }
}
/// Opens every sealed recording in `root` into a plain folder named after it (the layout Sora keeps before sealing), then
/// removes the sealed copy. A recording that does not open is left as it is. Returns how many were opened.
fn release_sealed(v: &Vault, root: &Path) -> usize {
    let Ok(list) = std::fs::read_dir(root) else { return 0 };
    let mut done = 0;
    for e in list.flatten() {
        let (dir, name) = (e.path(), e.file_name().to_string_lossy().to_string());
        if !dir.is_dir() || name.len() != 24 || !name.chars().all(|c| c.is_ascii_hexdigit()) { continue; }
        let Ok((_, bytes)) = v.open_bytes(&dir.join(v.file_name("data/meeting.json"))) else { continue };
        let Ok(meta) = serde_json::from_slice::<Meta>(&bytes) else { continue };
        if !valid_id(&meta.id) || v.folder_name(&meta.id) != name { continue; }
        let mut out = root.join(&meta.id);
        for n in 2.. { if !out.exists() { break; } out = root.join(format!("{} ({n})", meta.id)); }
        if unpack(v, &dir, &out).is_ok() && out.join("data").is_dir() { let _ = std::fs::remove_dir_all(&dir); done += 1; } else { let _ = std::fs::remove_dir_all(&out); }
    }
    done
}
/// Uninstall: the key that goes with Sora's data is the only way to open the sealed recordings, so they are opened first and
/// stay in the recordings folder as plain files, the sound included. Recordings still plain in `meeting-work` (being made or
/// worked on) move there too (they are plain whatever is chosen, and Sora seals them again on its next start). With `unlock` false
/// (the data is kept for a reinstall) the sealed ones stay sealed with their key. Without a key file there is nothing sealed to open.
pub fn release_all(app_data: &Path, local_data: &Path, unlock: bool) -> usize {
    let s: Settings = std::fs::read(app_data.join("meeting.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let root = if s.folder.is_empty() { documents().join("Sora Recordings") } else { PathBuf::from(s.folder) };
    let key_file = app_data.join("meeting.key");
    let mut done = 0;
    if unlock && key_file.is_file() {
        if let Some(v) = crate::sealed::key(&key_file).ok().and_then(|k| Vault::new(&k).ok()) { done += release_sealed(&v, &root); }
    }
    if let Ok(list) = std::fs::read_dir(local_data.join("meeting-work")) {
        for e in list.flatten() {
            let from = e.path();
            let to = root.join(file_name(&from));
            if !from.is_dir() || to.exists() || !valid_id(&file_name(&from)) { continue; }
            // shortcut: a copy when the folders are on different drives; both are Sora's own, so no cleanup beyond removing the source.
            let moved = std::fs::rename(&from, &to).is_ok() || vault::files_under(&from).iter().all(|(rel, p)| {
                let dst = to.join(rel);
                dst.parent().map_or(true, |d| std::fs::create_dir_all(d).is_ok()) && std::fs::copy(p, &dst).is_ok()
            }) && std::fs::remove_dir_all(&from).is_ok();
            if moved { done += 1; }
        }
    }
    done
}
fn file_name(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lasting_files_keep_their_names() {
        let id = "2026-11-17 20-00 Zoom";
        assert_eq!(canonical(id, "Rekaman.opus").as_deref(), Some("Rekaman.opus"));
        assert_eq!(canonical(id, "data/meeting.json").as_deref(), Some("data/meeting.json"));
        assert_eq!(canonical(id, &format!("data/{id}.json")).as_deref(), Some("data/meeting.json"));
        assert_eq!(canonical(id, &format!("data/{id}.transcript.json")).as_deref(), Some("data/transcript.json"));
        for skipped in ["Transkrip.txt", "Notulen.md", "data/transcript.json.tmp", "x.wav.part", "data/.tmpAb12"] { assert_eq!(canonical(id, skipped), None, "{skipped}"); }
    }

    #[test]
    fn the_recording_key_survives_losing_sora_data() {
        let temp = tempfile::tempdir().unwrap();
        let (data, folder) = (temp.path().join("data"), temp.path().join("Sora Recordings"));
        std::fs::create_dir_all(&data).unwrap();
        let file = data.join("meeting.key");
        let first = recording_key(&file, &folder).unwrap();
        // A Store uninstall removes Sora's data; the copy beside the recordings brings the key back.
        std::fs::remove_file(&file).unwrap();
        assert_eq!(recording_key(&file, &folder).unwrap(), first);
        // A copy this account cannot open (another PC) is left alone and does not block a new key.
        std::fs::remove_file(&file).unwrap();
        std::fs::write(folder.join(SPARE_KEY), b"from another PC").unwrap();
        assert_ne!(recording_key(&file, &folder).unwrap(), first);
        assert_eq!(std::fs::read(folder.join(SPARE_KEY)).unwrap(), b"from another PC");
    }

    #[test]
    fn uninstall_opens_sealed_recordings_into_plain_folders() {
        let temp = tempfile::tempdir().unwrap();
        let (root, work) = (temp.path().join("rec"), temp.path().join("work"));
        std::fs::create_dir_all(work.join("data")).unwrap();
        std::fs::write(work.join("Rekaman.opus"), vec![7u8; 1_500_000]).unwrap();
        let meta = Meta { id: "2026-12-03 10-00 Zoom".into(), title: "Weekly".into(), ..Default::default() };
        std::fs::write(work.join("data/meeting.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
        std::fs::write(work.join("data/transcript.json"), b"words").unwrap();
        let v = Vault::new(&[3u8; 32]).unwrap();
        let sealed = root.join(v.folder_name(&meta.id));
        store_files(&v, &sealed, &vault::files_under(&work)).unwrap();
        // A folder that is not a sealed recording and a sealed one of another key stay untouched.
        std::fs::create_dir_all(root.join("Mine")).unwrap();
        let other = Vault::new(&[4u8; 32]).unwrap();
        assert_eq!(release_sealed(&other, &root), 0);
        assert!(sealed.is_dir());
        assert_eq!(release_sealed(&v, &root), 1);
        let plain = root.join(&meta.id);
        assert_eq!(std::fs::read(plain.join("Rekaman.opus")).unwrap(), vec![7u8; 1_500_000]);
        assert_eq!(std::fs::read(plain.join("data/transcript.json")).unwrap(), b"words");
        assert!(!sealed.exists() && root.join("Mine").is_dir());
        assert_eq!(release_sealed(&v, &root), 0);
    }

    #[test]
    fn a_recording_seals_and_unpacks_the_same() {
        let temp = tempfile::tempdir().unwrap();
        let (work, sealed, back) = (temp.path().join("work"), temp.path().join("vault/abc"), temp.path().join("back"));
        std::fs::create_dir_all(work.join("data")).unwrap();
        std::fs::write(work.join("Rekaman.opus"), vec![5u8; 3_000_000]).unwrap();
        std::fs::write(work.join("data/meeting.json"), br#"{"id":"m","title":"Weekly"}"#).unwrap();
        std::fs::write(work.join("data/transcript.json"), b"secret words").unwrap();
        let v = Vault::new(&[1u8; 32]).unwrap();
        let files: Vec<(String, PathBuf)> = vault::files_under(&work);
        store_files(&v, &sealed, &files).unwrap();
        let names: Vec<String> = std::fs::read_dir(&sealed).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(names.len(), 3);
        assert!(names.iter().all(|n| n.ends_with(".sora") && !n.contains("Rekaman") && !n.contains("meeting")), "{names:?}");
        for n in &names { assert!(!std::fs::read(sealed.join(n)).unwrap().windows(6).any(|w| w == b"secret" || w == b"Weekly")); }
        unpack(&v, &sealed, &back).unwrap();
        for (rel, p) in &files { assert_eq!(std::fs::read(back.join(rel)).unwrap(), std::fs::read(p).unwrap(), "{rel}"); }
        // Sealing again without the transcript removes its old sealed file.
        store_files(&v, &sealed, &files[..2]).unwrap();
        assert_eq!(std::fs::read_dir(&sealed).unwrap().count(), 2);
        assert!(unpack(&Vault::new(&[2u8; 32]).unwrap(), &sealed, &temp.path().join("other")).is_err(), "another key");
        assert!(!safe_rel("../x") && !safe_rel("a/../b") && !safe_rel("C:/x") && !safe_rel("") && safe_rel("data/summary.json"));
    }
}
