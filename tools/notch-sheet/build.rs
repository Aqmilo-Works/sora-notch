//! Copies the notch's shared source twice into gen/: once as Windows compiles it (real Direct2D), once as a Mac does
//! (src/mac/win32), so one program can draw the same scenes with both and compare them.
use std::{fs, path::Path};
fn main() {
    let root = Path::new("../../src");
    for side in ["win", "mac"] {
        let to = Path::new("gen").join(side);
        let _ = fs::remove_dir_all(&to);
        fs::create_dir_all(to.join("win32")).unwrap();
        let (yes, no) = if side == "win" { ("all()", "any()") } else { ("any()", "all()") };
        let copy = |from: &str, name: &str, more: &str| {
            let from = root.join(from);
            println!("cargo:rerun-if-changed={}", from.display());
            let text = fs::read_to_string(&from).unwrap().replace("\r\n", "\n")
                .replace("cfg(all(test, win))", "cfg(any())").replace("cfg(test)", "cfg(any())")
                .replace("cfg(not(win))", &format!("cfg({no})")).replace("cfg(win)", &format!("cfg({yes})"))
                .replace("cfg_attr(not(win)", &format!("cfg_attr({no}")).replace("cfg_attr(win", &format!("cfg_attr({yes}"))
                .replace("crate::", &format!("crate::{side}::"))
                .replace("#[tauri::command]", "").replace("#[command]", "")
                .replace("../mac/senses.rs", "senses_os.rs")
                .replace("../../ui/", "../../../../ui/");
            fs::write(to.join(name), text + more).unwrap();
        };
        copy("win/draw.rs", "draw.rs", "");
        copy("marks.rs", "marks.rs", "");
        copy("media_kind.rs", "media_kind.rs", "");
        let pixels = if side == "win" { "unsafe fn pixels(ui: &Ui, x: i32, w: i32, h: i32) -> Vec<u8> {\n    let mut d = DIBSECTION::default();\n    let _ = GdiFlush();\n    assert!(GetObjectW(ui.dib, std::mem::size_of::<DIBSECTION>() as i32, Some(&mut d as *mut _ as _)) > 0);\n    (0..h).flat_map(|y| std::slice::from_raw_parts((d.dsBm.bmBits as *const u8).add(((y * ui.size.0 + x) * 4) as usize), w as usize * 4).to_vec()).collect()\n}\n" }
            else { "unsafe fn pixels(ui: &Ui, x: i32, w: i32, h: i32) -> Vec<u8> { ui.rt.copy((x, 0, w, h)) }\n" };
        copy("win/notch_ui.rs", "notch_ui.rs", &format!("\n#[path = \"../../src/scenes.rs\"]\npub mod scenes;\n{pixels}"));
        copy("win/senses.rs", "senses.rs", "\npub fn show(w: World) { *WORLD.lock().unwrap() = Some(Arc::new(w)); }\n");
        for f in ["mascot", "mascot_draw", "mood"] { copy(&format!("win/{f}.rs"), &format!("{f}.rs"), ""); }
        for f in ["mod", "draw2d", "system", "write"] { copy(&format!("mac/win32/{f}.rs"), &format!("win32/{f}.rs"), ""); }
        let more = if side == "mac" { "pub mod win32;\npub use crate::text_engine;\npub mod shell {\n    pub use crate::stubs::shell::*;\n    use super::win32::{HWND, RECT};\n    pub const HANDLE: HWND = HWND(1 as _);\n    pub fn monitor_of(_: &str) -> (RECT, f32) { (RECT { left: 0, top: 0, right: 1512, bottom: 982 }, 1.0) }\n}\n" } else { "" };
        fs::write(to.join("mod.rs"), format!("pub use crate::stubs::*;\npub mod draw;\npub mod marks;\npub mod media_kind;\n#[path = \"notch_ui.rs\"]\npub mod notch_ui;\n{more}")).unwrap();
        fs::write(to.join("senses_os.rs"), "pub(super) fn clock() -> (u32, String, String) { (11, \"11:42\".into(), \"Sun, 20 Dec\".into()) }\npub(super) fn untouched() -> u32 { 0 }\npub(super) fn program(_: u32) -> Option<String> { None }\npub(super) fn front() -> Option<(u32, String, String)> { None }\npub(super) fn known_game(_: &str) -> bool { false }\npub(super) fn load(_: &mut Option<(u64, u64)>) -> Option<f64> { None }\n").unwrap();
    }
}
