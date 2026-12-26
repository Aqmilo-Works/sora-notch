//! The macOS side of desktop (desktop.rs), its `os` module. Everything else there is shared.
#![allow(unused_imports, unused_unsafe)]
use super::*;
use crate::{hotkeys, shell, win32::HWND};

/// The app of this window (win32's HWND: a process id) is not Sora itself.
pub fn foreign_window(hwnd: HWND) -> bool { let pid = hwnd.0 as usize as u32; pid != 0 && pid != std::process::id() }
pub(super) fn register(value: &str, id: i32) -> Result<bool, String> {
    let Some((mods, vk)) = shortcut(value)? else { return Ok(false) };
    let key = hotkeys::key_code(vk).ok_or("That key is not on a Mac keyboard. Choose another one.")?;
    if hotkeys::register(id as u32, mods, key) { Ok(true) } else { Err("That shortcut is already in use. Choose another combination.".into()) }
}
pub(super) fn unregister(id: i32) { hotkeys::unregister(id as u32) }
/// How many presses of shortcut `id` are waiting.
pub(super) fn hotkey_hits(id: i32) -> usize { hotkeys::take(id as u32) }
pub(super) fn window_handle(w: &tauri::WebviewWindow) -> Option<tauri::WebviewWindow> { Some(w.clone()) }
pub(super) fn own_window(app: &tauri::AppHandle) -> Option<HWND> { app.get_webview_window("main").map(|_| shell::HANDLE).or_else(crate::notch_ui::hwnd) }
pub(super) fn foreground(_own: HWND) -> Option<(bool, bool)> { in_front() }
/// What the app in front does on the notch's display: (a window fills the space under the menu bar, one fills the whole
/// display). None while Sora itself is in front (Settings, the panel): the notch keeps whatever state it had.
pub(crate) fn in_front() -> Option<(bool, bool)> {
    let pid = shell::front();
    if pid as u32 == std::process::id() { return None; }
    let Some((display, usable, housing)) = shell::notch_display().filter(|_| pid != 0) else { return Some((false, false)) };
    let windows = windows_of(pid);
    // A full-screen window starts under the camera housing, whose strip macOS keeps black.
    let whole = (display.0, display.1 + housing, display.2, display.3 - housing);
    let full = windows.iter().any(|w| covers(*w, whole));
    Some((full || windows.iter().any(|w| covers(*w, usable)), full))
}
/// Whether a window (x, y, w, h in points) covers an area, give or take 2 points (pure; tested).
fn covers(win: (f64, f64, f64, f64), area: (f64, f64, f64, f64)) -> bool {
    win.0 <= area.0 + 2.0 && win.1 <= area.1 + 2.0 && win.0 + win.2 >= area.0 + area.2 - 2.0 && win.1 + win.3 >= area.1 + area.3 - 2.0
}
/// The bounds (points, top-left origin) of the normal windows of app `pid` now on screen, from the window server's list
/// (no permission needed for these).
fn windows_of(pid: i32) -> Vec<(f64, f64, f64, f64)> {
    use std::ffi::c_void;
    #[repr(C)] #[derive(Default, Clone, Copy)] struct Rect { x: f64, y: f64, w: f64, h: f64 }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative: u32) -> *const c_void;
        fn CGRectMakeWithDictionaryRepresentation(dict: *const c_void, rect: *mut Rect) -> bool;
        static kCGWindowOwnerPID: *const c_void;
        static kCGWindowLayer: *const c_void;
        static kCGWindowBounds: *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(a: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(a: *const c_void, i: isize) -> *const c_void;
        fn CFDictionaryGetValue(d: *const c_void, key: *const c_void) -> *const c_void;
        fn CFNumberGetValue(n: *const c_void, kind: isize, out: *mut c_void) -> bool;
        fn CFRelease(cf: *const c_void);
    }
    const ON_SCREEN_ONLY: u32 = 1; const EXCLUDE_DESKTOP: u32 = 16; const SINT32: isize = 3;
    let mut found = Vec::new();
    unsafe {
        let list = CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, 0);
        if list.is_null() { return found; }
        let num = |d: *const c_void, key: *const c_void| -> Option<i32> {
            let v = CFDictionaryGetValue(d, key);
            let mut out = 0i32;
            (!v.is_null() && CFNumberGetValue(v, SINT32, (&mut out as *mut i32).cast())).then_some(out)
        };
        for i in 0..CFArrayGetCount(list) {
            let d = CFArrayGetValueAtIndex(list, i);
            if num(d, kCGWindowOwnerPID) != Some(pid) || num(d, kCGWindowLayer) != Some(0) { continue; }
            let mut r = Rect::default();
            let b = CFDictionaryGetValue(d, kCGWindowBounds);
            if !b.is_null() && CGRectMakeWithDictionaryRepresentation(b, &mut r) && r.w > 0.0 { found.push((r.x, r.y, r.w, r.h)); }
        }
        CFRelease(list);
    }
    found
}
pub(super) fn pointer_on_edge(w: tauri::WebviewWindow) -> bool {
    if crate::platform::mouse_down()[0] { return false; } // dragging something: not a deliberate hover
    let (Some(cursor), Ok(pos), Ok(size), Ok(k)) = (crate::platform::cursor_pos(), w.outer_position(), w.outer_size(), w.scale_factor()) else { return false };
    in_edge_zone(pos.x + size.width as i32 / 2, pos.y, k, cursor)
}
/// The pointer is at the notch (in_drop_zone), wherever the notch is and whatever its state.
fn at_notch(cursor: (i32, i32)) -> bool {
    let Some((top, k)) = shell::top() else { return false };
    crate::notch_ui::notch_geometry().is_some_and(|(cx, bottom)| in_drop_zone(cx, top, bottom, k, cursor))
}
/// Watches the left mouse button: files on the drag pasteboard that were not there when it went down are a file drag. Sora
/// stays as it is until that drag is brought to the notch; only then does the Tray open.
#[derive(Default)]
pub(super) struct DragWatch { start: Option<((i32, i32), isize)>, dragging: bool, offered: bool }
impl DragWatch {
    pub(super) fn step(&mut self, app: &tauri::AppHandle) {
        if !crate::platform::mouse_down()[0] {
            if self.dragging { crate::notch_ui::drag_hint(false); }
            if self.offered { drag_end(app); }
            *self = Self::default();
            return;
        }
        let Some(at) = shell::cursor() else { return };
        let Some((origin, before)) = self.start else { self.start = Some((at, shell::drag_count())); return };
        let far = 14 * 14 * shell::top().map_or(1.0, |t| t.1 * t.1) as i32;
        // Files on their way out of Sora's own Tray are not coming in.
        if !self.dragging && (at.0 - origin.0).pow(2) + (at.1 - origin.1).pow(2) >= far && !crate::drag_out::holding(app) && shell::drag_count() != before && shell::drag_has_files() {
            self.dragging = true;
            crate::notch_ui::drag_hint(true);
        }
        if self.dragging && !self.offered && at_notch(at) { self.offered = true; drag_offer(app); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_zoomed_window_is_not_a_full_screen_one() {
        // A 14" MacBook Pro: the menu bar is 37 points high, the camera housing 32.
        let (usable, whole) = ((0.0, 37.0, 1512.0, 945.0), (0.0, 32.0, 1512.0, 950.0));
        assert!(covers((0.0, 37.0, 1512.0, 945.0), usable) && !covers((0.0, 37.0, 1512.0, 945.0), whole));
        assert!(covers((0.0, 32.0, 1512.0, 950.0), whole) && covers((0.0, 0.0, 1512.0, 982.0), whole));
        assert!(!covers((100.0, 100.0, 800.0, 600.0), usable));
        assert!(foreign_window(HWND(4242 as _)) && !foreign_window(HWND(std::ptr::null_mut())) && !foreign_window(HWND(std::process::id() as usize as _)));
    }
}
