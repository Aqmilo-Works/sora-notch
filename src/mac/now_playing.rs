//! What plays in any app of this Mac, as the media sessions tell it on Windows. A small helper (now_playing.js, run by
//! macOS' own osascript) says it once a second; commands go to MediaRemote from here. Where macOS does not answer the
//! helper, platform.rs asks Spotify and Music themselves, as before.
use std::{io::BufRead, process::{Command, Stdio}, sync::{Mutex, Once}, time::{Duration, Instant}};
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Playing { ok: bool, pub app: String, pub title: String, pub artist: String, pub album: String, pub playing: bool, pub position: f64, pub duration: f64, pub rate: f64, art: String, mime: String }
struct Seen { now: Playing, at: Instant, /** The title's cover as a data URL. */ cover: Option<String> }
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// Takes one line of the helper's (pure; tested): the cover comes once and stays while the title does.
fn take(last: Option<Seen>, line: &str, at: Instant) -> Option<Seen> {
    let mut now: Playing = serde_json::from_str(line).ok()?;
    if !now.ok { return None; }
    let art = std::mem::take(&mut now.art);
    let mime = if now.mime.starts_with("image/") { now.mime.as_str() } else { "image/jpeg" };
    let cover = if !art.is_empty() { Some(format!("data:{mime};base64,{art}")) } else { last.filter(|l| (&l.now.app, &l.now.title, &l.now.artist) == (&now.app, &now.title, &now.artist)).and_then(|l| l.cover) };
    Some(Seen { now, at, cover })
}
fn listen() {
    loop {
        let started = Instant::now();
        let child = Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", include_str!("now_playing.js")]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        if let Ok(mut child) = child {
            if let Some(out) = child.stdout.take() {
                for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                    if let Ok(mut s) = SEEN.lock() { *s = take(s.take(), &line, Instant::now()); }
                }
            }
            let _ = child.wait();
        }
        // It ended on purpose after a while: again at once. It could not start: later.
        if started.elapsed() < Duration::from_secs(60) { if let Ok(mut s) = SEEN.lock() { *s = None; } std::thread::sleep(Duration::from_secs(120)); }
    }
}
/// What plays (or is paused) now and its cover. None: macOS does not say; a Playing without a title: nothing.
pub fn now() -> Option<(Playing, Option<String>)> {
    static START: Once = Once::new();
    START.call_once(|| { std::thread::spawn(listen); });
    let seen = SEEN.lock().ok()?;
    let s = seen.as_ref().filter(|s| s.at.elapsed() < Duration::from_secs(10))?;
    let mut now = s.now.clone();
    if now.playing { now.position += s.at.elapsed().as_secs_f64() * if now.rate > 0.0 { now.rate } else { 1.0 }; }
    if now.duration > 0.0 { now.position = now.position.min(now.duration); }
    Some((now, s.cover.clone()))
}
/// "toggle", "next", "previous" or "seek" (seconds) for whatever plays; false when MediaRemote is not there.
pub fn command(action: &str, position: f64) -> bool {
    unsafe fn symbol(name: &std::ffi::CStr) -> Option<*mut std::ffi::c_void> {
        let lib = libc::dlopen(c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote".as_ptr(), libc::RTLD_LAZY);
        if lib.is_null() { return None; }
        Some(libc::dlsym(lib, name.as_ptr())).filter(|p| !p.is_null())
    }
    unsafe {
        if action == "seek" {
            let Some(f) = symbol(c"MRMediaRemoteSetElapsedTime") else { return false };
            std::mem::transmute::<*mut std::ffi::c_void, extern "C" fn(f64)>(f)(position);
            return true;
        }
        // kMRTogglePlayPause, kMRNextTrack, kMRPreviousTrack.
        let code = match action { "toggle" => 2, "next" => 4, "previous" => 5, _ => return false };
        symbol(c"MRMediaRemoteSendCommand").is_some_and(|f| std::mem::transmute::<*mut std::ffi::c_void, extern "C" fn(i32, *const std::ffi::c_void) -> bool>(f)(code, std::ptr::null()))
    }
}
/// The name media_kind.rs knows a Mac app by, where its bundle id does not say it.
pub fn family(app: &str) -> String {
    match app {
        "com.apple.Music" => "AppleMusic".into(),
        "com.apple.TV" => "AppleTV".into(),
        "com.microsoft.edgemac" => "MSEdge".into(),
        // Safari and the browsers built on Chrome's or its engine.
        "com.apple.Safari" | "com.apple.SafariTechnologyPreview" | "company.thebrowser.Browser" | "company.thebrowser.dia" | "com.kagi.kagimacOS" | "com.duckduckgo.macos.browser" | "app.zen-browser.zen" => format!("Chrome {app}"),
        "com.colliderli.iina" | "com.apple.QuickTimePlayerX" => format!("mpv {app}"),
        _ => app.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_helpers_lines() {
        let t = Instant::now();
        let first = take(None, r#"{"ok":true,"title":"Song","artist":"Band","album":"","duration":200,"rate":1,"position":12.5,"playing":true,"app":"com.google.Chrome","art":"QUJD","mime":"image/png"}"#, t).unwrap();
        assert_eq!((first.now.title.as_str(), first.now.position, first.cover.as_deref()), ("Song", 12.5, Some("data:image/png;base64,QUJD")));
        let same = take(Some(first), r#"{"ok":true,"title":"Song","artist":"Band","app":"com.google.Chrome","playing":false}"#, t).unwrap();
        assert!(same.cover.is_some() && !same.now.playing, "paused, the cover stays");
        assert!(take(Some(same), r#"{"ok":true,"title":"Other","app":"com.google.Chrome"}"#, t).unwrap().cover.is_none());
        assert!(take(None, r#"{"ok":true}"#, t).unwrap().now.title.is_empty(), "nothing plays");
        assert!(take(None, r#"{"ok":false}"#, t).is_none() && take(None, "", t).is_none(), "macOS does not say");
    }
    #[test]
    fn mac_apps_are_the_kind_they_are_on_windows() {
        use crate::media_kind::{kind, Kind};
        let of = |app: &str, title: &str| kind(&family(app), title, "", "", &[]);
        assert_eq!([of("com.apple.Music", "x"), of("com.spotify.client", "x"), of("com.apple.TV", "x")], [Kind::Music, Kind::Music, Kind::Film]);
        assert_eq!([of("com.apple.Safari", "Band - Song (Official Music Video)"), of("com.microsoft.edgemac", "Judul (Lirik)"), of("com.apple.Safari", "Kuliah 3")], [Kind::Music, Kind::Music, Kind::Other]);
        assert_eq!([of("org.videolan.vlc", "movie.mkv"), of("com.colliderli.iina", "movie.mp4")], [Kind::Film, Kind::Film]);
    }
}
