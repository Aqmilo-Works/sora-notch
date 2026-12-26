//! What the shared notch (win/notch_ui.rs, win/mascot_draw.rs, win/draw.rs) uses of Windows, made for the Mac under the
//! same names, so the notch, its mascot and its cards are one code on both systems. Those files say
//! `use crate::win32 as windows`; the drawing is in draw2d.rs, the words in write.rs (CoreText), messages and timers in
//! system.rs, and the real window, pointer and keyboard in ../shell.rs.
#![allow(non_snake_case, non_camel_case_types, dead_code, unused_imports, clippy::upper_case_acronyms)]
mod draw2d;
mod system;
mod write;
pub use system::{listen, play_wav};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Matrix3x2 { pub M11: f32, pub M12: f32, pub M21: f32, pub M22: f32, pub M31: f32, pub M32: f32 }
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct POINT { pub x: i32, pub y: i32 }
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct BOOL(pub i32);
impl BOOL { pub fn as_bool(self) -> bool { self.0 != 0 } }
/// The notch's own window, or another app (its process id): the Mac has no window numbers to compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct HWND(pub *mut std::ffi::c_void);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct WPARAM(pub usize);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct LPARAM(pub isize);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct LRESULT(pub isize);

pub mod core {
    /// Why something did not work.
    #[derive(Debug, Clone, Copy)]
    pub struct Error(pub &'static str);
    impl std::fmt::Display for Error { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.0) } }
    pub type Result<T> = std::result::Result<T, Error>;
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PCWSTR(pub *const u16);
    /// One Direct2D object as another kind of itself.
    pub trait Interface: Clone { fn cast<T>(&self) -> Result<T> where Self: Into<T> { Ok(self.clone().into()) } }
    impl Interface for super::draw2d::ID2D1DCRenderTarget {}
    impl Interface for super::draw2d::ID2D1Brush {}
    /// Only names nobody reads here (a font's language).
    macro_rules! named { ($s:literal) => { $crate::win32::core::PCWSTR(std::ptr::null()) } }
    pub(crate) use named as w;
}
pub mod Foundation { pub mod Numerics { pub use super::super::Matrix3x2; } }
pub mod Win32 {
    pub mod Foundation { pub use super::super::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM}; }
    pub mod Graphics {
        pub mod Direct2D { pub use super::super::super::draw2d::*; pub mod Common { pub use super::super::super::super::draw2d::*; } }
        pub mod DirectWrite { pub use super::super::super::write::*; }
        pub mod Dxgi { pub mod Common { pub use super::super::super::super::draw2d::{DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM}; } }
        pub mod Dwm { pub use super::super::super::system::DwmFlush; }
    }
    pub mod UI {
        pub mod Input { pub mod KeyboardAndMouse { pub use super::super::super::super::system::keys::*; } }
        pub mod WindowsAndMessaging { pub use super::super::super::system::messages::*; }
    }
}
