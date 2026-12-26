//! The letters on a Mac: CoreText with Sora's own Poppins; what Poppins has no letter for (emoji, 中文, العربية) comes from
//! the Mac's own fonts. Used only through write.rs.
use std::{ffi::c_void, ptr::null};
use super::Words;

#[repr(C)] #[derive(Clone, Copy)] struct Range { at: isize, len: isize }
#[repr(C)] #[derive(Clone, Copy)] struct Point { x: f64, y: f64 }
#[repr(C)] #[derive(Clone, Copy)] struct Size { w: f64, h: f64 }
type Ref = *const c_void;
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFRelease(o: Ref);
    fn CFDataCreate(a: Ref, bytes: *const u8, len: isize) -> Ref;
    fn CFStringCreateWithCharacters(a: Ref, chars: *const u16, len: isize) -> Ref;
    fn CFDictionaryCreate(a: Ref, keys: *const Ref, values: *const Ref, n: isize, k: *const c_void, v: *const c_void) -> Ref;
    fn CFAttributedStringCreate(a: Ref, s: Ref, attributes: Ref) -> Ref;
}
// (Core Graphics' own types are plain pointers here; objc2-core-graphics names them.)
#[allow(clashing_extern_declarations)]
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGDataProviderCreateWithCFData(d: Ref) -> Ref;
    fn CGFontCreateWithDataProvider(p: Ref) -> Ref;
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: Ref, info: u32) -> Ref;
    fn CGContextSetRGBFillColor(c: Ref, r: f64, g: f64, b: f64, a: f64);
    fn CGContextSetShouldSmoothFonts(c: Ref, on: bool);
    fn CGContextSetShouldAntialias(c: Ref, on: bool);
    fn CGContextSetAllowsFontSubpixelPositioning(c: Ref, on: bool);
    fn CGContextSetShouldSubpixelPositionFonts(c: Ref, on: bool);
    fn CGContextScaleCTM(c: Ref, x: f64, y: f64);
    fn CGContextSetTextPosition(c: Ref, x: f64, y: f64);
}
#[link(name = "CoreText", kind = "framework")]
extern "C" {
    static kCTFontAttributeName: Ref;
    static kCTForegroundColorFromContextAttributeName: Ref;
    fn CTFontCreateWithGraphicsFont(f: Ref, size: f64, matrix: Ref, attributes: Ref) -> Ref;
    fn CTLineCreateWithAttributedString(s: Ref) -> Ref;
    fn CTLineCreateTruncatedLine(line: Ref, width: f64, kind: u32, token: Ref) -> Ref;
    fn CTLineGetTypographicBounds(line: Ref, ascent: *mut f64, descent: *mut f64, leading: *mut f64) -> f64;
    fn CTLineGetTrailingWhitespaceWidth(line: Ref) -> f64;
    fn CTLineGetOffsetForStringIndex(line: Ref, at: isize, second: *mut f64) -> f64;
    fn CTLineDraw(line: Ref, c: Ref);
    fn CTTypesetterCreateWithAttributedString(s: Ref) -> Ref;
    fn CTTypesetterSuggestLineBreak(t: Ref, start: isize, width: f64) -> isize;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" { static kCFBooleanTrue: Ref; }

/// A CoreFoundation object of ours, let go when dropped. `None` when the system could not make it.
struct Owned(Ref);
impl Owned { fn new(o: Ref) -> Option<Self> { (!o.is_null()).then_some(Self(o)) } }
impl Drop for Owned { fn drop(&mut self) { unsafe { CFRelease(self.0) } } }

/// Sora's Poppins (regular, medium, semi-bold), read once for each thread that draws.
fn face(weight: i32) -> Option<Ref> {
    thread_local! { static FACES: [Option<Owned>; 3] = [include_bytes!("../fonts/Poppins-Regular.ttf") as &[u8], include_bytes!("../fonts/Poppins-Medium.ttf"), include_bytes!("../fonts/Poppins-SemiBold.ttf")].map(|bytes| unsafe {
        let data = Owned::new(CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize))?;
        let provider = Owned::new(CGDataProviderCreateWithCFData(data.0))?;
        Owned::new(CGFontCreateWithDataProvider(provider.0))
    }); }
    FACES.with(|f| f[match weight { ..=450 => 0, 451..=550 => 1, _ => 2 }].as_ref().map(|f| f.0))
}
/// The words with their font, drawn in the colour set at the time.
fn dressed(text: &[u16], size: f32, weight: i32) -> Option<Owned> {
    unsafe {
        let font = Owned::new(CTFontCreateWithGraphicsFont(face(weight)?, size as f64, null(), null()))?;
        let s = Owned::new(CFStringCreateWithCharacters(null(), text.as_ptr(), text.len() as isize))?;
        let (keys, values) = ([kCTFontAttributeName, kCTForegroundColorFromContextAttributeName], [font.0, kCFBooleanTrue]);
        let look = Owned::new(CFDictionaryCreate(null(), keys.as_ptr(), values.as_ptr(), 2, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks))?;
        Owned::new(CFAttributedStringCreate(null(), s.0, look.0))
    }
}
/// One line of words and its width without the spaces at its end.
pub struct Line { line: Option<Owned>, pub width: f32 }
impl Line {
    fn new(line: Option<Owned>) -> Self {
        let width = line.as_ref().map_or(0.0, |l| unsafe { CTLineGetTypographicBounds(l.0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) - CTLineGetTrailingWhitespaceWidth(l.0) });
        Self { line, width: width.max(0.0) as f32 }
    }
    pub fn offset(&self, at: u32) -> f32 { self.line.as_ref().map_or(0.0, |l| unsafe { CTLineGetOffsetForStringIndex(l.0, at as isize, std::ptr::null_mut()) as f32 }) }
    /// Its letters stand on `base` (pixels from the top; the nearest whole one, which keeps them sharp), starting at `x`.
    pub fn draw(&self, to: &mut Words, k: f32, x: f32, base: f32, [r, g, b]: [f32; 3]) {
        let Some(line) = &self.line else { return };
        unsafe {
            let Some(space) = Owned::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB)) else { return };
            // kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little: BGRA in memory.
            let Some(c) = Owned::new(CGBitmapContextCreate(to.bgra.as_mut_ptr().cast(), to.w as usize, to.h as usize, 8, to.w as usize * 4, space.0, 2 | 2 << 12)) else { return };
            CGContextSetShouldAntialias(c.0, true);
            // Grey edges as on Windows; the Mac's font smoothing would make white letters bolder.
            CGContextSetShouldSmoothFonts(c.0, false);
            CGContextSetAllowsFontSubpixelPositioning(c.0, true);
            CGContextSetShouldSubpixelPositionFonts(c.0, true);
            CGContextSetRGBFillColor(c.0, r as f64, g as f64, b as f64, 1.0);
            // This picture's first row is its top; the Mac counts from the bottom.
            CGContextScaleCTM(c.0, k as f64, k as f64);
            CGContextSetTextPosition(c.0, (x / k) as f64, ((to.h as f32 - base.round()) / k) as f64);
            CTLineDraw(line.0, c.0);
        }
    }
}
/// One line, cut with "…" when it is wider than `max`.
pub fn line(text: &[u16], size: f32, weight: i32, max: Option<f32>) -> Line {
    let whole = Line::new(dressed(text, size, weight).and_then(|s| Owned::new(unsafe { CTLineCreateWithAttributedString(s.0) })));
    let (Some(max), Some(l)) = (max.filter(|m| whole.width > *m), &whole.line) else { return whole };
    let dots = dressed(&[0x2026], size, weight).and_then(|s| Owned::new(unsafe { CTLineCreateWithAttributedString(s.0) }));
    // kCTLineTruncationEnd; none when not even the dots fit.
    let cut = dots.and_then(|d| Owned::new(unsafe { CTLineCreateTruncatedLine(l.0, max as f64, 1, d.0) }));
    Line::new(cut)
}
/// Where each line ends (UTF-16) when the words wrap within `width`.
pub fn breaks(text: &[u16], size: f32, weight: i32, width: f32) -> Vec<usize> {
    let mut out = Vec::new();
    let Some(t) = dressed(text, size, weight).and_then(|s| Owned::new(unsafe { CTTypesetterCreateWithAttributedString(s.0) })) else { return out };
    let mut at = 0;
    while at < text.len() {
        let n = unsafe { CTTypesetterSuggestLineBreak(t.0, at as isize, width as f64) };
        at = (at + n.max(1) as usize).min(text.len());
        out.push(at);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().collect() }
    #[test]
    fn poppins_measures_as_on_windows() {
        // DirectWrite's own widths (tools/notch-sheet, fonts.rs).
        for (size, weight, width) in [(10.0, 400, 41.71), (15.0, 600, 65.925), (20.0, 500, 86.22)] {
            let l = line(&wide("Hxg 11:42"), size, weight, None);
            assert!((l.width - width).abs() < 0.3, "{size} {weight}: {} not {width}", l.width);
            assert!(l.offset(0) == 0.0 && (l.offset(9) - l.width).abs() < 0.1 && l.offset(3) > l.offset(1));
        }
    }
    #[test]
    fn long_words_are_cut_or_wrapped() {
        let t = wide("A long message that does not fit in the width of the card at all");
        let cut = line(&t, 14.0, 400, Some(120.0));
        assert!(cut.width <= 120.0 && cut.width > 80.0, "{}", cut.width);
        let lines = breaks(&t, 14.0, 400, 160.0);
        assert!(lines.len() > 2 && *lines.last().unwrap() == t.len() && lines.windows(2).all(|w| w[0] < w[1]), "{lines:?}");
        assert!(breaks(&wide(&"x".repeat(80)), 14.0, 400, 100.0).len() > 3, "a word longer than the line is broken too");
        assert!(breaks(&[], 14.0, 400, 100.0).is_empty() && line(&[], 14.0, 400, Some(10.0)).width == 0.0);
    }
    #[test]
    fn letters_are_drawn_the_right_way_up() {
        let mut w = Words { w: 60, h: 40, bgra: vec![0; 60 * 40 * 4] };
        // An L stands on its line: the foot (wide) is at the bottom.
        line(&wide("L"), 20.0, 600, None).draw(&mut w, 1.0, 10.0, 30.0, [1.0, 1.0, 1.0]);
        let lit = |y: usize| (0..60).filter(|x| w.bgra[(y * 60 + x) * 4 + 3] > 120).count();
        assert!(lit(28) > lit(20) && lit(20) > 0 && lit(33) == 0 && lit(10) == 0, "{:?}", (10..35).map(lit).collect::<Vec<_>>());
    }
    #[test]
    fn emoji_and_other_scripts_are_drawn() {
        for s in ["😀", "你好", "مرحبا"] {
            let mut w = Words { w: 120, h: 40, bgra: vec![0; 120 * 40 * 4] };
            let l = line(&wide(s), 20.0, 400, None);
            l.draw(&mut w, 1.0, 4.0, 30.0, [1.0, 1.0, 1.0]);
            assert!(l.width > 10.0 && w.bgra.chunks_exact(4).filter(|p| p[3] > 100).count() > 30, "{s}");
        }
    }
}
