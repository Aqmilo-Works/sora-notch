//! The macOS side of notices (notices.rs), its `os` module. Everything else there is shared.
#![allow(unused_imports)]
use super::*;

/// The alarm sound on macOS: one of the system sounds, played once, without waiting.
pub(super) fn ring() { let _ = std::process::Command::new("/usr/bin/afplay").arg("/System/Library/Sounds/Glass.aiff").spawn(); }
/// macOS windows do not fade in; this one belongs over the notch and its page.
pub(super) fn no_fade(window: &WebviewWindow) { crate::shell::float(window); }
/// The reminder's window follows the notch, and its page hears what the notch is now, as on Windows.
pub(super) fn follow_notch(window: &WebviewWindow, start: (i32, i32), attached: bool, width: i32, dpi: f64) {
    let (w, label) = (window.clone(), window.label().to_string());
    crate::shell::float(window);
    thread::spawn(move || {
        let (mut last, mut shown) = (start, None::<serde_json::Value>);
        // Until the reminder's window is gone.
        while w.app_handle().get_webview_window(&label).is_some() {
            thread::sleep(Duration::from_millis(10));
            let Some(geom) = crate::notch_ui::notch_geometry() else { continue };
            let (at, place) = notice_place(width, dpi, geom, crate::notch_ui::capsule_rect());
            if at != last { crate::shell::put(&w, at); last = at; }
            // The page already drew the start; afterwards only changes (joined, let go, the capsule's exact spot).
            let first = shown.is_none() && place["attached"] == attached;
            if first { shown = Some(place); continue; }
            if shown.as_ref() != Some(&place) { let _ = w.emit_to(label.as_str(), "notice-place", &place); shown = Some(place); }
        }
    });
}
