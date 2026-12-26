//! The part of DirectWrite the notch uses: a line of Poppins cut with "…" where it gets too wide, words wrapped to a
//! width, their measures, and where a caret goes. The letters come from the system (`engine`: CoreText); how tall a line
//! is and where it stands are DirectWrite's own measures of Poppins, so everything sits where it does on Windows.
#![allow(non_snake_case, non_camel_case_types)]
use std::rc::Rc;
use super::{core::{Result, PCWSTR}, BOOL};
#[cfg(target_os = "macos")]
#[path = "coretext.rs"]
mod engine;
// tools/notch-sheet, on a Windows PC.
#[cfg(not(target_os = "macos"))]
use crate::text_engine as engine;

/// A line's height and how far down its letters stand, in parts of the font size (Poppins: ascent 1.05, descent .35, gap .1).
const LINE: f32 = 1.5;
const STAND: f32 = 1.15;

macro_rules! values { ($($t:ident { $($v:ident = $n:expr),* })*) => { $(#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)] pub struct $t(pub i32); $(pub const $v: $t = $t($n);)*)* } }
values! {
    DWRITE_FACTORY_TYPE { DWRITE_FACTORY_TYPE_SHARED = 0 }
    DWRITE_FONT_WEIGHT { DWRITE_FONT_WEIGHT_NORMAL = 400, DWRITE_FONT_WEIGHT_MEDIUM = 500, DWRITE_FONT_WEIGHT_SEMI_BOLD = 600 }
    DWRITE_FONT_STYLE { DWRITE_FONT_STYLE_NORMAL = 0 }
    DWRITE_FONT_STRETCH { DWRITE_FONT_STRETCH_NORMAL = 5 }
    DWRITE_WORD_WRAPPING { DWRITE_WORD_WRAPPING_WRAP = 0, DWRITE_WORD_WRAPPING_NO_WRAP = 1 }
    DWRITE_TRIMMING_GRANULARITY { DWRITE_TRIMMING_GRANULARITY_CHARACTER = 1 }
}
#[derive(Clone, Copy, Default)]
pub struct DWRITE_TRIMMING { pub granularity: DWRITE_TRIMMING_GRANULARITY, pub delimiter: u32, pub delimiterCount: u32 }
#[derive(Clone, Copy, Default, Debug)]
pub struct DWRITE_TEXT_METRICS { pub width: f32, pub height: f32, pub lineCount: u32 }
#[derive(Clone, Copy, Default, Debug)]
pub struct DWRITE_LINE_METRICS { pub baseline: f32, pub height: f32 }
#[derive(Clone, Copy, Default)]
pub struct DWRITE_HIT_TEST_METRICS;

/// A picture the words are drawn into: BGRA, premultiplied, top row first.
pub struct Words { pub w: i32, pub h: i32, pub bgra: Vec<u8> }

/// The fonts Sora carries: always there.
#[derive(Clone)]
pub struct IDWriteFontCollection;
#[derive(Clone)]
pub struct IDWriteFactory;
pub fn DWriteCreateFactory(_: DWRITE_FACTORY_TYPE) -> Result<IDWriteFactory> { Ok(IDWriteFactory) }
pub struct IDWriteInlineObject;
#[derive(Default)]
pub struct IDWriteTextFormat { size: f32, weight: i32, wraps: std::cell::Cell<bool>, cuts: std::cell::Cell<bool> }
impl IDWriteTextFormat {
    pub fn SetWordWrapping(&self, w: DWRITE_WORD_WRAPPING) -> Result<()> { self.wraps.set(w == DWRITE_WORD_WRAPPING_WRAP); Ok(()) }
    pub fn SetTrimming(&self, _: &DWRITE_TRIMMING, _: &IDWriteInlineObject) -> Result<()> { self.cuts.set(true); Ok(()) }
}
impl IDWriteFactory {
    #[allow(clippy::too_many_arguments)]
    pub fn CreateTextFormat(&self, _: PCWSTR, _: Option<&IDWriteFontCollection>, weight: DWRITE_FONT_WEIGHT, _: DWRITE_FONT_STYLE, _: DWRITE_FONT_STRETCH, size: f32, _: PCWSTR) -> Result<IDWriteTextFormat> { Ok(IDWriteTextFormat { size, weight: weight.0, wraps: true.into(), cuts: false.into() }) }
    pub fn CreateEllipsisTrimmingSign(&self, _: &IDWriteTextFormat) -> Result<IDWriteInlineObject> { Ok(IDWriteInlineObject) }
    pub fn CreateTextLayout(&self, text: &[u16], f: &IDWriteTextFormat, width: f32, _: f32) -> Result<IDWriteTextLayout> {
        let mut lines = Vec::new();
        if f.wraps.get() {
            let mut from = 0;
            for to in engine::breaks(text, f.size, f.weight, width) { lines.push(engine::line(&text[from..to], f.size, f.weight, None)); from = to; }
        }
        if lines.is_empty() { lines.push(engine::line(text, f.size, f.weight, f.cuts.get().then_some(width))); }
        Ok(IDWriteTextLayout(Rc::new(Layout { width: lines.iter().map(|l| l.width).fold(0.0, f32::max), lines, size: f.size })))
    }
}
struct Layout { lines: Vec<engine::Line>, width: f32, size: f32 }
#[derive(Clone)]
pub struct IDWriteTextLayout(Rc<Layout>);
impl IDWriteTextLayout {
    pub fn GetMetrics(&self, m: &mut DWRITE_TEXT_METRICS) -> Result<()> { let (width, height) = self.size(); *m = DWRITE_TEXT_METRICS { width, height, lineCount: self.0.lines.len() as u32 }; Ok(()) }
    pub fn GetLineMetrics(&self, out: Option<&mut [DWRITE_LINE_METRICS]>, n: &mut u32) -> Result<()> {
        *n = self.0.lines.len() as u32;
        for l in out.into_iter().flatten().take(self.0.lines.len()) { *l = DWRITE_LINE_METRICS { baseline: STAND * self.0.size, height: LINE * self.0.size }; }
        Ok(())
    }
    /// Where the caret stands before the letter at `at` (UTF-16), in one line of words.
    pub fn HitTestTextPosition(&self, at: u32, _: BOOL, x: &mut f32, y: &mut f32, _: &mut DWRITE_HIT_TEST_METRICS) -> Result<()> { (*x, *y) = (self.0.lines[0].offset(at), 0.0); Ok(()) }
    pub(super) fn size(&self) -> (f32, f32) { (self.0.width, LINE * self.0.size * self.0.lines.len() as f32) }
    /// Draws the words into `to`, `k` pixels to a unit, their box's top left at (x, y) pixels.
    pub(super) fn draw(&self, to: &mut Words, k: f32, x: f32, y: f32, rgb: [f32; 3]) {
        for (i, l) in self.0.lines.iter().enumerate() { l.draw(to, k, x, y + (LINE * i as f32 + STAND) * self.0.size * k, rgb); }
    }
}
