//! Draws the notch's scenes with real Direct2D (as on Windows) and with the Mac's own drawing (src/mac/win32), and tells
//! how far apart they are. The words come from DirectWrite in both: a Mac's own (CoreText) only run on a Mac.
//! From this folder: CARGO_TARGET_DIR=../../target/notch-sheet cargo run --offline -- <folder for the pictures>
#![allow(non_snake_case, dead_code, unused)]
extern crate self as tauri;
extern crate self as webview2_com;
extern crate self as wvcore;
pub mod stubs;
pub mod text_engine;
use std::path::PathBuf;

// ---- the parts of Tauri and WebView2 the notch names
pub trait Interface { fn cast<T: Default>(&self) -> Result<T, ()> { Err(()) } }
pub trait Emitter { fn emit<T>(&self, _: &str, _: T) -> Result<(), ()> { Ok(()) } fn emit_to<T>(&self, _: &str, _: &str, _: T) -> Result<(), ()> { Ok(()) } }
pub trait Manager { fn get_webview_window(&self, _: &str) -> Option<WebviewWindow> { None } fn path(&self) -> Paths { Paths } }
pub struct Paths;
impl Paths { pub fn app_data_dir(&self) -> Result<PathBuf, ()> { Err(()) } }
#[derive(Clone)] pub struct AppHandle;
impl Emitter for AppHandle {} impl Manager for AppHandle {}
pub struct Tray; impl Tray { pub fn set_icon(&self, _: Option<image::Image>) -> Result<(), ()> { Ok(()) } }
impl AppHandle { pub fn tray_by_id(&self, _: &str) -> Option<Tray> { None } }
#[derive(Clone, PartialEq)] pub struct WebviewWindow;
impl Emitter for WebviewWindow {}
pub struct Raw(pub *mut std::ffi::c_void);
pub struct View; pub struct Controller; #[derive(Default)] pub struct Core;
impl View { pub fn controller(&self) -> Controller { Controller } }
impl Controller { pub fn SetIsVisible(&self, _: bool) -> Result<(), ()> { Ok(()) } pub fn CoreWebView2(&self) -> Result<Core, ()> { Err(()) } }
impl Interface for Core {}
pub struct TrySuspendCompletedHandler;
impl TrySuspendCompletedHandler { pub fn create(_: Box<dyn Fn(i32, i32) -> Result<(), ()>>) -> i32 { 0 } }
pub mod Microsoft { pub mod Web { pub mod WebView2 { pub mod Win32 {
    #[derive(Default)] pub struct ICoreWebView2_19; #[derive(Default)] pub struct ICoreWebView2_3;
    pub const COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW: i32 = 0; pub const COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL: i32 = 1;
    impl ICoreWebView2_19 { pub fn SetMemoryUsageTargetLevel(&self, _: i32) -> Result<(), ()> { Ok(()) } }
    impl ICoreWebView2_3 { pub fn TrySuspend(&self, _: &i32) -> Result<(), ()> { Ok(()) } pub fn Resume(&self) -> Result<(), ()> { Ok(()) } }
} } } }
impl WebviewWindow {
    pub fn hide(&self) -> Result<(), ()> { Ok(()) } pub fn show(&self) -> Result<(), ()> { Ok(()) } pub fn set_focus(&self) -> Result<(), ()> { Ok(()) } pub fn destroy(&self) -> Result<(), ()> { Ok(()) }
    pub fn hwnd(&self) -> Result<Raw, ()> { Err(()) }
    pub fn set_size(&self, _: PhysicalSize) -> Result<(), ()> { Ok(()) } pub fn set_position(&self, _: PhysicalPosition) -> Result<(), ()> { Ok(()) }
    pub fn set_always_on_top(&self, _: bool) -> Result<(), ()> { Ok(()) }
    pub fn with_webview(&self, _: impl FnOnce(View)) -> Result<(), ()> { Ok(()) }
}
pub struct PhysicalSize; impl PhysicalSize { pub fn new(_: u32, _: u32) -> Self { Self } }
pub struct PhysicalPosition; impl PhysicalPosition { pub fn new(_: i32, _: i32) -> Self { Self } }
pub enum WebviewUrl { App(PathBuf) }
pub struct WebviewWindowBuilder;
impl WebviewWindowBuilder {
    pub fn new(_: &AppHandle, _: &str, _: WebviewUrl) -> Self { Self } pub fn title(self, _: &str) -> Self { self } pub fn inner_size(self, _: f64, _: f64) -> Self { self }
    pub fn decorations(self, _: bool) -> Self { self } pub fn transparent(self, _: bool) -> Self { self } pub fn shadow(self, _: bool) -> Self { self } pub fn resizable(self, _: bool) -> Self { self }
    pub fn always_on_top(self, _: bool) -> Self { self } pub fn skip_taskbar(self, _: bool) -> Self { self } pub fn visible(self, _: bool) -> Self { self } pub fn build(self) -> Result<WebviewWindow, ()> { Err(()) }
}
pub mod image { pub struct Image; impl Image { pub fn from_bytes(_: &[u8]) -> Result<Image, ()> { Err(()) } } }
pub mod async_runtime { pub fn spawn<T>(_: T) {} }

// ---- the two sides
#[path = "../gen/win/mod.rs"] pub mod win;
#[path = "../gen/mac/mod.rs"] pub mod mac;

pub struct Shot { pub name: String, pub w: usize, pub h: usize, pub bgra: Vec<u8>, pub ms: f64 }
/// Over the grey of a desktop, so see-through edges count too.
fn over(p: &[u8]) -> [i32; 3] { let a = 255 - p[3] as i32; [p[2] as i32 + 92 * a / 255, p[1] as i32 + 78 * a / 255, p[0] as i32 + 70 * a / 255] }
fn main() {
    let out = PathBuf::from(std::env::args().nth(1).expect("a folder for the pictures"));
    std::fs::create_dir_all(&out).unwrap();
    let scales: Vec<f32> = std::env::args().nth(2).map_or(vec![1.0, 1.5, 2.0], |s| s.split(',').map(|v| v.parse().unwrap()).collect());
    let mut worst = 0.0f64;
    println!("{:<34} {:>11} {:>6} {:>6} {:>7} {:>8} {:>8}", "scene", "size", "mean", "max", ">24", "win ms", "mac ms");
    for k in scales {
        let (a, b) = (win::notch_ui::scenes::draw(k), mac::notch_ui::scenes::draw(k));
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.name, b.name);
            let same_size = (a.w, a.h) == (b.w, b.h);
            let (w, h) = (a.w.max(b.w), a.h.max(b.h));
            let at = |s: &Shot, x: usize, y: usize| if x < s.w && y < s.h { over(&s.bgra[(y * s.w + x) * 4..][..4]) } else { [92, 78, 70] };
            let mut sheet = ::image::RgbImage::new(w as u32, (h * 3 + 8) as u32);
            let (mut sum, mut max, mut far) = (0.0f64, 0, 0);
            for y in 0..h { for x in 0..w {
                let (p, q) = (at(a, x, y), at(b, x, y));
                let d = (0..3).map(|i| (p[i] - q[i]).abs()).max().unwrap();
                sum += d as f64; max = max.max(d); far += (d > 24) as usize;
                let px = |v: [i32; 3]| ::image::Rgb(v.map(|c| c.clamp(0, 255) as u8));
                sheet.put_pixel(x as u32, y as u32, px(p)); sheet.put_pixel(x as u32, (y + h + 4) as u32, px(q)); sheet.put_pixel(x as u32, (y + h * 2 + 8) as u32, px([(d * 4).min(255); 3]));
            } }
            let mean = sum / (w * h) as f64;
            worst = worst.max(mean);
            println!("{:<34} {:>11} {:>6.3} {:>6} {:>7} {:>8.2} {:>8.2}{}", format!("{} @{k}", a.name), format!("{}x{}", a.w, a.h), mean, max, far, a.ms, b.ms, if same_size { "" } else { "  SIZES DIFFER" });
            sheet.save(out.join(format!("{} @{k}.png", a.name))).unwrap();
        }
    }
    println!("largest mean difference: {worst:.3} of 255");
    let folder = out.join("macs");
    std::fs::create_dir_all(&folder).unwrap();
    for (name, sheet) in mac::notch_ui::scenes::macs() { sheet.save(folder.join(format!("{name}.png"))).unwrap(); }
    println!("done");
}
