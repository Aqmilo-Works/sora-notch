//! What macOS lets Sora do only after you allow it (System Settings > Privacy & Security): see other apps' windows and hear
//! their sound, the microphone, chat notifications, typing a path into Terminal. macOS lists an app there only once the app
//! has asked, so Sora asks first and opens the page after.
use std::{ffi::c_void, process::Command, sync::mpsc, time::{Duration, UNIX_EPOCH}};
use block2::RcBlock;
use objc2::{class, msg_send, runtime::Bool};
use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString};
use tauri::{AppHandle, Manager};

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" { fn CGPreflightScreenCaptureAccess() -> bool; fn CGRequestScreenCaptureAccess() -> bool; }
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" { fn AXIsProcessTrusted() -> bool; fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool; }
#[link(name = "AVFoundation", kind = "framework")]
extern "C" { static AVMediaTypeAudio: *const NSString; }

/// Other apps' window titles and sound (Screen & System Audio Recording). The first answer is remembered by macOS for as
/// long as Sora runs, so a title that can be read counts too.
pub(crate) fn screen() -> bool {
    let (me, allowed) = (std::process::id(), unsafe { CGPreflightScreenCaptureAccess() });
    allowed || crate::meeting::window_titles().keys().any(|pid| *pid != me)
}
/// Notification Center's database (Full Disk Access). This file opens with nothing less, and trying is what lists Sora.
pub(crate) fn disk() -> bool {
    std::env::var_os("HOME").is_some_and(|h| std::fs::File::open(std::path::Path::new(&h).join("Library/Application Support/com.apple.TCC/TCC.db")).is_ok())
}
fn accessibility() -> bool { unsafe { AXIsProcessTrusted() } }
/// AVAuthorizationStatus: 0 not asked yet, 1 and 2 refused, 3 allowed.
fn microphone() -> isize { unsafe { msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: AVMediaTypeAudio] } }
/// Whether the microphone may be used. The first time macOS asks you, and this waits for the answer.
pub(crate) fn ask_microphone() -> bool {
    match microphone() { 3 => return true, 0 => {}, _ => return false }
    let (tx, rx) = mpsc::channel();
    let answered = RcBlock::new(move |yes: Bool| { let _ = tx.send(yes.as_bool()); });
    unsafe { let _: () = msg_send![class!(AVCaptureDevice), requestAccessForMediaType: AVMediaTypeAudio, completionHandler: &*answered]; }
    rx.recv_timeout(Duration::from_secs(90)).unwrap_or(false)
}
/// Asks macOS for one permission, which also puts Sora in its list, then opens that list. Fixed addresses only.
pub(crate) fn ask(what: &str) -> Result<(), String> {
    let page = match what {
        "screen" => { if !screen() { unsafe { CGRequestScreenCaptureAccess(); } } "Privacy_ScreenCapture" }
        // macOS' own question is enough the first time.
        "microphone" => { if microphone() == 0 { ask_microphone(); return Ok(()); } "Privacy_Microphone" }
        "disk" => { disk(); "Privacy_AllFiles" }
        "accessibility" => {
            let prompt = NSDictionary::from_slices(&[ns_string!("AXTrustedCheckOptionPrompt")], &[&*NSNumber::new_bool(true)]);
            unsafe { AXIsProcessTrustedWithOptions((&*prompt as *const NSDictionary<NSString, NSNumber>).cast()); }
            "Privacy_Accessibility"
        }
        "network" => "Privacy_LocalNetwork",
        _ => return Err("Unknown permission.".into()),
    };
    Command::new("open").arg(format!("x-apple.systempreferences:com.apple.preference.security?{page}")).spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// What is allowed now, for Settings.
#[tauri::command]
pub async fn permissions_state() -> serde_json::Value {
    tauri::async_runtime::spawn_blocking(|| serde_json::json!({ "screen": screen(), "microphone": microphone() == 3, "disk": disk(), "accessibility": accessibility() })).await.unwrap_or_default()
}
#[tauri::command]
pub async fn permission_ask(what: String) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || ask(&what)).await.map_err(|e| e.to_string())? }

/// Without a paid Apple signature every update is a new program to macOS: what the last Sora was allowed stays switched on
/// in System Settings, counts for nothing, and stops macOS from asking again. So the first start of a build clears what it
/// was not really given, and macOS asks as if for the first time.
pub fn start(app: &AppHandle) {
    let Some((file, build)) = app.path().app_data_dir().ok().map(|d| d.join("permissions-build")).zip(this_build()) else { return };
    if std::fs::read_to_string(&file).is_ok_and(|b| b == build) { return; }
    for (service, allowed) in [("ScreenCapture", screen()), ("SystemPolicyAllFiles", disk()), ("Accessibility", accessibility()), ("Microphone", microphone() == 3), ("AppleEvents", false)] {
        if !allowed { let _ = Command::new("/usr/bin/tccutil").args(["reset", service, &app.config().identifier]).output(); }
    }
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file, build);
}
/// This Sora.app's program: its size and when it was made (copying keeps both). None outside an app.
fn this_build() -> Option<String> {
    let exe = std::env::current_exe().ok().filter(|e| e.ancestors().any(|p| p.extension().is_some_and(|x| x == "app")))?;
    let meta = std::fs::metadata(exe).ok()?;
    Some(format!("{}-{}", meta.len(), meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs()))
}
