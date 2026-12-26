//! What the notch calls elsewhere in Sora: nothing happens here, the scenes set everything themselves.
#![allow(dead_code, unused_variables)]
use crate::AppHandle;
pub mod desktop {
    use super::*;
    use std::sync::atomic::AtomicBool;
    #[derive(Clone)] pub struct Mascot { pub head: String, pub sleep: u32 }
    pub struct Preferences { pub mascot: Mascot, pub feature_agents: bool }
    pub static DRAG_ACTIVE: AtomicBool = AtomicBool::new(false);
    pub fn preferences(_: &AppHandle) -> Preferences { Preferences { mascot: Mascot { head: "circle".into(), sleep: 3 }, feature_agents: false } }
    pub fn notch_layout(_: &AppHandle) -> (String, String, String) { ("center".into(), "primary".into(), String::new()) }
    pub fn notch_sizes(_: &AppHandle) -> [u32; 3] { [100; 3] }
    pub fn edge_enabled(_: &AppHandle) -> bool { true }
    pub fn mark_hidden(_: &AppHandle) {}
    pub fn want_tab(_: &AppHandle, _: &str) {}
    pub fn reveal(_: &AppHandle) {}
    pub fn hide_now(_: &AppHandle) {}
    pub fn collapsed(_: &AppHandle) {}
    pub fn hidden(_: &AppHandle) -> bool { false }
    pub fn foreign_window<T>(_: T) -> bool { false }
    pub fn tray_release() {}
    pub fn tray_held() -> bool { false }
}
pub struct Now { pub title: String, pub position: f64, pub duration: f64, pub artwork: Option<String> }
pub mod platform {
    pub fn tray_icon() -> &'static [u8] { &[] }
    pub fn media_playing() -> Option<Vec<[String; 4]>> { None }
    pub fn media_read(_: bool) -> Result<Option<super::Now>, String> { Ok(None) }
}
pub mod chat_notices { pub fn restore_banners() {} pub fn open(_: String) {} }
pub mod whatsapp {
    use super::*;
    pub fn is_reply_target(target: &str) -> bool { target.starts_with("wa:") }
    pub fn chat_typing(_: String, _: bool) {}
    pub async fn wa_send(_: String, _: String) -> Result<(), String> { Ok(()) }
    pub fn want_reply(_: &AppHandle, _: &str) {}
}
pub mod board { pub fn board_clip_text() -> Option<String> { None } }
pub mod prompter { pub fn reading() -> bool { false } }
pub mod lan_receive { pub fn decide(_: &str, _: bool) {} pub fn status() -> (String, f32) { ("Receiving 3 of 7 from Phone".into(), 0.43) } }
pub mod agents { pub fn decide_from_notice(_: &str, _: bool) {} }
pub mod health { pub fn health_drank() {} }
pub mod drag_out { use super::*; pub fn holding(_: &AppHandle) -> bool { false } pub fn dragging_out(_: &AppHandle) -> bool { false } }
pub mod notices { use super::*; pub fn timer_finished(_: &AppHandle) {} }
pub mod steam { pub fn steam_running() -> u32 { 0 } pub fn name_of(_: u32) -> Option<String> { None } }
pub async fn weather(_: f64, _: f64) -> Result<(), String> { Ok(()) }
/// mac/shell.rs, without a Mac.
pub mod shell {
    pub enum Shape { Arrow, Hand, Text }
    pub fn refresh_rate() -> f64 { 60.0 }
    pub fn play(_: &'static [u8]) {}
    pub fn pointer_shape(_: Shape) {}
    pub fn cursor() -> Option<(i32, i32)> { None }
    pub fn front() -> i32 { 0 }
    pub fn pressed(_: usize) -> bool { false }
    pub fn focus() {}
    pub fn release_keys() {}
    pub fn hide() {}
    pub fn click_through(_: bool) {}
    pub fn create() -> bool { true }
    pub fn place(_: (i32, i32), _: (i32, i32), _: f32) {}
    pub fn present<T>(_: &T, _: (i32, i32, i32, i32), _: f32) {}
    pub fn monitors() -> Vec<(String, String, bool)> { Vec::new() }
    pub fn camera_of(_: &str) -> Option<(i32, i32, i32)> { None }
    pub fn page_built(_: &crate::WebviewWindow) {}
    pub fn page_show(_: &crate::WebviewWindow) {}
    pub fn page_hide(_: &crate::WebviewWindow, _: isize) {}
    pub fn page_place(_: &crate::WebviewWindow, _: [f64; 4], _: Option<[f64; 5]>) {}
    pub fn dialog(_: bool, _: Option<crate::WebviewWindow>) {}
}
