//! The macOS side of update (update.rs), its `os` module. Everything else there is shared.
#![allow(unused_imports)]
use super::*;

/// This system's entry in the manifest's release files: the release's .dmg (one for both CPUs), the same file people
/// download. Not "macos": Sora 1.0.0 looks there, runs on macOS 12 and 13 too and would replace itself with a Sora that
/// cannot open. It gets the same Sora in a small app that knows better (tools/mac-ci/bridge.sh).
pub(super) const PLATFORM: &str = "macos14";
/// The download is a disk image (UDIF: a "koly" block in its last 512 bytes). What is inside is checked once mounted.
pub(super) fn is_program(data: &[u8]) -> Result<(), String> {
    let ok = data.len() > 512 && &data[data.len() - 512..data.len() - 508] == b"koly";
    if ok { Ok(()) } else { Err("The download is not Sora for macOS.".into()) }
}
/// Whether an app that asks for macOS `wants` ("14.2"; empty: any) opens on this one (pure; tested).
fn opens_on(wants: &str, here: (u32, u32)) -> bool {
    let mut n = wants.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    here >= (n.next().unwrap_or(0), n.next().unwrap_or(0))
}
/// Mounts the .dmg (hidden, read-only), copies its Sora.app beside the running one (ditto keeps permissions, symlinks and
/// the signature), swaps the two bundles (the old one is removed on next start, platform::remove_old_update) and opens
/// the new one.
pub(super) fn swap_in(app: &tauri::AppHandle, data: &[u8]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(err)?;
    let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).ok_or("Sora is not running from Sora.app, so it cannot update itself.")?.to_path_buf();
    let parent = bundle.parent().ok_or("No folder around Sora.app.")?;
    let work = parent.join(".sora-update");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("Cannot write beside Sora.app ({e}). Move it to Applications."))?;
    let fail = |msg: String| { let _ = std::fs::remove_dir_all(&work); Err(msg) };
    let dmg = work.join("update.dmg");
    if let Err(e) = std::fs::write(&dmg, data) { return fail(e.to_string()); }
    let mount = work.join("mnt");
    let attached = std::process::Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]).arg(&mount).arg(&dmg)
        .stdout(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    if !attached { return fail("The update could not be opened.".into()); }
    let fresh = work.join("Sora.app");
    let copied = mount.join("Sora.app").join("Contents").join("MacOS").is_dir()
        && std::process::Command::new("ditto").arg(mount.join("Sora.app")).arg(&fresh).status().is_ok_and(|s| s.success());
    let _ = std::process::Command::new("hdiutil").args(["detach", "-quiet"]).arg(&mount).status();
    if !copied || !fresh.is_dir() { return fail("The update does not hold Sora.app.".into()); }
    let wants = std::process::Command::new("plutil").args(["-extract", "LSMinimumSystemVersion", "raw", "-o", "-"]).arg(fresh.join("Contents").join("Info.plist"))
        .output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let here = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
    if !opens_on(&wants, (here.majorVersion as u32, here.minorVersion as u32)) { return fail(format!("This update needs macOS {wants} or later.")); }
    let old = bundle.with_extension("app.old");
    let _ = std::fs::remove_dir_all(&old);
    if let Err(e) = std::fs::rename(&bundle, &old) { return fail(format!("Could not replace Sora.app ({e}).")); }
    if let Err(e) = std::fs::rename(&fresh, &bundle) { let _ = std::fs::rename(&old, &bundle); return fail(format!("Could not install the update ({e}).")); }
    let _ = std::fs::remove_dir_all(&work);
    crate::focus::stop_owned(&app.state::<crate::focus::FocusState>());
    std::process::Command::new("open").arg("-n").arg(&bundle).args(["--args", "--updated"]).spawn().map_err(|e| format!("Updated, but Sora could not restart ({e}). Open it again manually."))?;
    app.exit(0);
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn an_update_for_a_newer_macos_is_refused() {
        for (wants, here, ok) in [("14.2", (14, 2), true), ("14.2", (14, 1), false), ("14.2", (13, 7), false), ("14.2", (26, 0), true), ("", (12, 3), true)] {
            assert_eq!(super::opens_on(wants, here), ok, "{wants} {here:?}");
        }
    }
}
