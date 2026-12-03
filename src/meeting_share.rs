//! Share: a plain copy of a recording's sound (M4A), summary or transcript (PDF) in Downloads\Sora Shared, for a chat or an
//! e-mail. With a password, everything goes into one AES-256 ZIP instead. These copies are the only plain files of a
//! recording outside Sora, made only on this click; the panel says so.
use super::*;
use super::vault;
#[path = "meeting_pdf.rs"]
mod pdf;

const PARTS: [&str; 3] = ["audio", "summary", "transcript"];
pub const MIN_PASSWORD: usize = 8;

pub(crate) fn shared_folder(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().download_dir().map_err(|e| e.to_string())?.join("Sora Shared");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}
/// Where shared copies are made before they reach Downloads. Emptied at start in case a crash left plain files.
pub(crate) fn share_temp(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = work_root(app).with_file_name("meeting-share");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}
/// A recording's title, or its id when it has none.
pub(crate) fn title_of(app: &AppHandle, id: &str) -> String {
    note_read(app, id, "json").and_then(|b| serde_json::from_slice::<Meta>(&b).ok()).map(|m| m.title).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| id.to_string())
}

/// Saves the picked parts (audio, summary, transcript) to Downloads\Sora Shared; returns the names and sizes saved.
#[tauri::command]
pub async fn meeting_share(app: AppHandle, id: String, parts: Vec<String>, password: Option<String>) -> Result<Value, String> {
    feature_on(&app)?;
    tauri::async_runtime::spawn_blocking(move || share(&app, &id, &parts, password.as_deref())).await.map_err(|e| e.to_string())?
}
pub(super) fn share(app: &AppHandle, id: &str, parts: &[String], password: Option<&str>) -> Result<Value, String> {
    if parts.is_empty() || parts.iter().any(|p| !PARTS.contains(&p.as_str())) { return Err("Pick what to share.".into()); }
    if password.is_some_and(|p| p.chars().count() < MIN_PASSWORD) { return Err(format!("Use a password of at least {MIN_PASSWORD} characters.")); }
    let want = |p: &str| parts.iter().any(|x| x == p);
    let title = title_of(app, id);
    let base = safe_name(&title);
    let out_dir = shared_folder(app)?;
    // Beside the work folder, never inside it: whatever is in there is sealed and shredded as a recording.
    let temp = tempfile::tempdir_in(share_temp(app)?).map_err(|e| e.to_string())?;
    // (name inside a ZIP, name on its own, plain file)
    let mut made: Vec<(&str, String, PathBuf)> = vec![];
    let result = (|| -> Result<Vec<PathBuf>, String> {
        if want("audio") {
            let _plain = checkout(app, id)?;
            let out = temp.path().join("meeting.m4a");
            sound_copy(app, id, &out)?;
            made.push(("meeting.m4a", format!("{base}.m4a"), out));
        }
        if want("summary") {
            let md = crate::local_ai::summary_doc(app, id, true)?;
            let out = temp.path().join("summary.pdf");
            std::fs::write(&out, pdf::document(&pdf::markdown_lines(&md))).map_err(|e| e.to_string())?;
            made.push(("summary.pdf", format!("{base} summary.pdf"), out));
        }
        if want("transcript") {
            let t = crate::local_ai::read_transcript(app, id)?;
            let text = crate::local_ai::export_text(&t, &title, "txt").unwrap_or_default();
            let mut lines = vec![pdf::Line::Title(title.clone()), pdf::Line::Note("Transcript made by AI. It can be wrong.".into())];
            lines.extend(text.lines().map(|l| pdf::Line::Text(l.to_string())));
            let out = temp.path().join("transcript.pdf");
            std::fs::write(&out, pdf::document(&lines)).map_err(|e| e.to_string())?;
            made.push(("transcript.pdf", format!("{base} transcript.pdf"), out));
        }
        if let Some(password) = password {
            let out = unique(&out_dir, &base, "zip");
            zip_with_password(&made.iter().map(|(inner, _, p)| (*inner, p.as_path())).collect::<Vec<_>>(), password, &out)?;
            return Ok(vec![out]);
        }
        let mut saved = vec![];
        for (_, name, p) in &made {
            let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
            let out = unique(&out_dir, stem, ext);
            std::fs::copy(p, &out).map_err(|e| e.to_string())?;
            saved.push(out);
        }
        Ok(saved)
    })();
    vault::shred_dir(temp.path());
    let saved = result?;
    let files: Vec<Value> = saved.iter().map(|p| json!({ "name": p.file_name().map(|n| n.to_string_lossy().to_string()), "size": std::fs::metadata(p).map_or(0, |m| m.len()) })).collect();
    Ok(json!({ "files": files }))
}
/// The meeting's sound with your microphone mixed in, as M4A (AAC) for any phone.
fn sound_copy(app: &AppHandle, id: &str, out: &Path) -> Result<(), String> {
    let (audio, _) = files_of(app, id).ok_or("That recording has no sound.")?;
    let mic = audio_of(audio.parent().unwrap_or(Path::new(".")), &format!("{id} (mic)"));
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let (ffmpeg, _locks) = crate::convert::engines::Engine::Ffmpeg.prepare(&cache.join("converter")).map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(&ffmpeg);
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-protocol_whitelist", "file", "-i"]).arg(&audio);
    if let Some(mic) = &mic { cmd.arg("-i").arg(mic).args(["-filter_complex", "[0:a][1:a]amix=inputs=2:duration=longest:normalize=0[a]", "-map", "[a]"]); }
    cmd.args(["-vn", "-ac", "1", "-c:a", "aac", "-b:a", "64k", "-movflags", "+faststart", "-f", "mp4"]).arg(out)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let (mut child, _job) = crate::convert::engines::spawn_jobbed(&mut cmd)?;
    let ok = child.wait().map_err(|e| e.to_string())?.success();
    if !ok || std::fs::metadata(out).map_or(0, |m| m.len()) < 200 { return Err("Could not make the sound file.".into()); }
    Ok(())
}
/// One ZIP with AES-256 (WinZip AE-2), which 7-Zip, WinRAR and ZArchiver open (pure file work; tested).
fn zip_with_password(files: &[(&str, &Path)], password: &str, out: &Path) -> Result<(), String> {
    use std::io::Write;
    use zip::{write::SimpleFileOptions, AesMode, CompressionMethod, ZipWriter};
    let tmp = out.with_extension("zip.part");
    let result = (|| -> Result<(), String> {
        let mut zip = ZipWriter::new(std::io::BufWriter::new(File::create(&tmp).map_err(|e| e.to_string())?));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).with_aes_encryption(AesMode::Aes256, password);
        for (name, path) in files {
            zip.start_file(*name, options).map_err(|e| e.to_string())?;
            zip.write_all(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())
    })();
    match result { Ok(()) => std::fs::rename(&tmp, out).map_err(|e| e.to_string()), Err(e) => { let _ = std::fs::remove_file(&tmp); Err(e) } }
}
/// A shared copy by its name only: the page never gets or gives a path.
fn shared_file(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains(['\\', '/', ':']) || name.contains("..") { return Err("That file is gone.".into()); }
    let p = shared_folder(app)?.join(name);
    if !p.is_file() { return Err("That file is gone.".into()); }
    Ok(p)
}
/// Drags shared copies out of the panel, onto a chat or a folder.
#[tauri::command]
pub async fn meeting_share_drag(app: AppHandle, window: tauri::WebviewWindow, names: Vec<String>) -> Result<crate::drag_out::DragEnd, String> {
    if names.is_empty() { return Err("That file is gone.".into()); }
    let paths = names.iter().map(|n| shared_file(&app, n).map(|p| p.to_string_lossy().to_string())).collect::<Result<Vec<_>, _>>()?;
    crate::drag_out::drag_from(&app, &window, paths).await.map_err(|e| e.to_string())
}
/// Puts shared copies in Send or the Tray, as dropping files there does.
#[tauri::command]
pub fn meeting_share_to(app: AppHandle, names: Vec<String>, to: String) -> Result<(), String> {
    let paths = names.iter().map(|n| shared_file(&app, n)).collect::<Result<Vec<_>, _>>()?;
    match to.as_str() {
        "send" => app.emit("send-updated", crate::send_add_paths(&app, paths).map_err(|e| e.to_string())?),
        "tray" => app.emit("shelf-updated", crate::add_paths(&app, paths).map_err(|e| e.to_string())?),
        _ => return Err("Unknown place.".into()),
    }.map_err(|e| e.to_string())
}
/// Shows a shared copy in Explorer.
#[tauri::command]
pub fn meeting_share_show(app: AppHandle, name: String) -> Result<(), String> {
    let p = shared_file(&app, &name)?;
    crate::local_ai::reveal(&p);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_file_comes_back_whole_from_a_password_zip() {
        let dir = tempfile::tempdir().unwrap();
        let (a, out) = (dir.path().join("a.m4a"), dir.path().join("x.zip"));
        // Sound-like bytes that do not compress.
        let mut x = 0x9e3779b97f4a7c15u64;
        let data: Vec<u8> = (0..3_000_000).map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 24) as u8 }).collect();
        std::fs::write(&a, &data).unwrap();
        zip_with_password(&[("meeting.m4a", &a)], "correct horse", &out).unwrap();
        assert!(std::fs::metadata(&out).unwrap().len() > data.len() as u64 * 9 / 10, "all of it is inside");
        let mut z = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        let mut back = vec![];
        std::io::Read::read_to_end(&mut z.by_name_decrypt("meeting.m4a", b"correct horse").unwrap(), &mut back).unwrap();
        assert!(back == data, "the same bytes");
    }

    /// Opens a real Explorer window; the caller checks what is selected and closes it.
    #[test]
    #[ignore = "opens Explorer"]
    fn explorer_selects_a_file_in_a_folder_with_spaces() {
        let dir = std::path::PathBuf::from(std::env::var_os("SORA_REVEAL_DIR").expect("SORA_REVEAL_DIR"));
        crate::local_ai::reveal(&dir.join("Weekly sync, final.zip"));
    }

    #[test]
    fn a_password_zip_opens_only_with_its_password() {
        let dir = tempfile::tempdir().unwrap();
        let (a, out) = (dir.path().join("a.pdf"), dir.path().join("x.zip"));
        std::fs::write(&a, b"%PDF- secret summary").unwrap();
        zip_with_password(&[("summary.pdf", &a)], "correct horse", &out).unwrap();
        assert!(!std::fs::read(&out).unwrap().windows(6).any(|w| w == b"secret"));
        let mut z = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        assert!(z.by_name_decrypt("summary.pdf", b"wrong pass").is_err());
        let mut f = z.by_name_decrypt("summary.pdf", b"correct horse").unwrap();
        let mut back = vec![];
        std::io::Read::read_to_end(&mut f, &mut back).unwrap();
        assert_eq!(back, b"%PDF- secret summary");
        assert!(!out.with_extension("zip.part").exists());
    }
}
