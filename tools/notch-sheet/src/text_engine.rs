//! Stands in for mac/win32/coretext.rs on a Windows PC: the same questions, answered by DirectWrite and Direct2D.
use windows::{core::{w, Interface}, Foundation::Numerics::Matrix3x2, Win32::{Foundation::RECT, Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Gdi::*}}};
use crate::mac::win32::Win32::Graphics::DirectWrite::Words;
thread_local! { static DW: (IDWriteFactory, IDWriteFontCollection, ID2D1Factory) = unsafe {
    let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
    let fonts = crate::win::draw::poppins(&dw).unwrap();
    (dw, fonts, D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap())
}; }
unsafe fn layout(text: &[u16], size: f32, weight: i32, wrap: bool, cut: bool, width: f32) -> IDWriteTextLayout { DW.with(|(dw, fonts, _)| {
    let f = dw.CreateTextFormat(w!("Poppins"), fonts, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us")).unwrap();
    f.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP }).unwrap();
    if cut { let sign = dw.CreateEllipsisTrimmingSign(&f).unwrap(); f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign).unwrap(); }
    dw.CreateTextLayout(text, &f, width, 400.0).unwrap()
}) }
pub struct Line { layout: IDWriteTextLayout, pub width: f32 }
pub fn line(text: &[u16], size: f32, weight: i32, max: Option<f32>) -> Line { unsafe {
    let layout = layout(text, size, weight, false, max.is_some(), max.unwrap_or(100_000.0));
    let mut m = DWRITE_TEXT_METRICS::default();
    layout.GetMetrics(&mut m).unwrap();
    Line { layout, width: m.width }
} }
pub fn breaks(text: &[u16], size: f32, weight: i32, width: f32) -> Vec<usize> { unsafe {
    if text.is_empty() { return Vec::new(); }
    let l = layout(text, size, weight, true, false, width);
    let (mut lines, mut n) = (vec![DWRITE_LINE_METRICS::default(); 200], 0);
    l.GetLineMetrics(Some(&mut lines), &mut n).unwrap();
    lines[..n as usize].iter().scan(0, |at, l| { *at += l.length as usize; Some(*at) }).collect()
} }
impl Line {
    pub fn offset(&self, at: u32) -> f32 { unsafe { let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default()); self.layout.HitTestTextPosition(at, windows::Win32::Foundation::BOOL(0), &mut x, &mut y, &mut m).unwrap(); x } }
    /// Draws it at `x`, its letters standing on `base` (pixels), `k` pixels to a unit. On whole pixels, as coretext.rs does; so
    /// does Direct2D itself at 96 dpi. At more its own rounding leaves a line up to half a pixel away: the difference at 2x.
    pub fn draw(&self, to: &mut Words, k: f32, x: f32, base: f32, rgb: [f32; 3]) { unsafe { DW.with(|(_, _, d2d)| {
        let rt = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() }).unwrap();
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: to.w, biHeight: -to.h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let (dc, mut bits) = (CreateCompatibleDC(None), std::ptr::null_mut());
        let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let old = SelectObject(dc, dib);
        let n = (to.w * to.h * 4) as usize;
        std::ptr::copy_nonoverlapping(to.bgra.as_ptr(), bits as *mut u8, n);
        rt.BindDC(dc, &RECT { left: 0, top: 0, right: to.w, bottom: to.h }).unwrap();
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let mut l = [DWRITE_LINE_METRICS::default()];
        let mut lines = 0;
        self.layout.GetLineMetrics(Some(&mut l), &mut lines).unwrap();
        rt.BeginDraw();
        rt.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x, M32: base.round() - l[0].baseline * k });
        let brush = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: rgb[0], g: rgb[1], b: rgb[2], a: 1.0 }, None).unwrap();
        rt.DrawTextLayout(D2D_POINT_2F { x: 0.0, y: 0.0 }, &self.layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NO_SNAP);
        rt.EndDraw(None, None).unwrap();
        let _ = GdiFlush();
        std::ptr::copy_nonoverlapping(bits as *const u8, to.bgra.as_mut_ptr(), n);
        SelectObject(dc, old); let _ = DeleteObject(dib); let _ = DeleteDC(dc);
    }) } }
}
