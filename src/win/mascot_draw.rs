//! Draws the mascot (mascot.rs) and what stands beside it with Direct2D and DirectWrite. All in notch px: the closed
//! notch is 292 x 64, `base` puts x 0 on its middle and y 0 on its top.
use std::{cell::RefCell, collections::HashMap, rc::Rc};
// A Mac draws with the same names (mac/win32).
#[cfg(not(win))]
use crate::win32 as windows;
#[cfg_attr(not(win), allow(unused_imports))]
use windows::{core::{w, Interface, PCWSTR}, Foundation::Numerics::Matrix3x2, Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::*}};
use super::{mascot::{bars, ring, weather_icon, Kind, Mascot, Paint, Rgb, Shape, Side, AMBER, WHITE}, senses::{Cover, World}};
use crate::draw::{mul, pt, rect, scale, translate, wide};

/// Where the words next to the head start and where the right side ends, from the middle; the widest the right side's words are.
const START: f32 = -55.0;
const END: f32 = 124.0;
const MOST: f32 = 80.0;

struct Text { layout: IDWriteTextLayout, width: f32, base: f32 }
/// Which words, how large (half px), how heavy, how wide at most.
type Words = (String, u32, i32, u32);
/// Where one face is drawn: how visible it is, its size and drop, and how much of what stands beside it shows.
#[derive(Clone, Copy)]
pub struct Face { pub alpha: f32, pub grow: f32, pub dy: f32, pub beside: f32, /** How far it sits at its own place (0: in the middle, as in the drag offer). */ pub seat: f32, pub sides: f32, /** A red dot sits at the right end. */ pub recording: bool, /** Device pixels in one notch px. */ pub px: f32 }
pub struct Pen {
    rt: ID2D1RenderTarget, d2d: ID2D1Factory, dw: IDWriteFactory, fonts: Option<IDWriteFontCollection>, family: Vec<u16>, stroke: ID2D1StrokeStyle,
    texts: RefCell<HashMap<Words, Rc<Text>>>, cover: RefCell<Option<(u64, u32, Option<ID2D1Bitmap>)>>,
}
fn rgba(c: Rgb, a: f64) -> D2D1_COLOR_F { D2D1_COLOR_F { r: c[0] as f32 / 255.0, g: c[1] as f32 / 255.0, b: c[2] as f32 / 255.0, a: a as f32 } }
impl Pen {
    pub fn new(rt: &ID2D1DCRenderTarget, d2d: &ID2D1Factory, dw: &IDWriteFactory, fonts: &Option<IDWriteFontCollection>, family: &[u16], stroke: &ID2D1StrokeStyle) -> windows::core::Result<Self> {
        Ok(Self { rt: rt.cast()?, d2d: d2d.clone(), dw: dw.clone(), fonts: fonts.clone(), family: family.to_vec(), stroke: stroke.clone(), texts: Default::default(), cover: Default::default() })
    }
    unsafe fn brush(&self, paint: &Paint, alpha: f64) -> Option<ID2D1Brush> {
        match paint {
            Paint::Flat(c) => self.rt.CreateSolidColorBrush(&rgba(*c, alpha), None).ok()?.cast().ok(),
            Paint::Lit { x, y, from, to, stops } => {
                let stops: Vec<D2D1_GRADIENT_STOP> = stops.iter().map(|(at, c)| D2D1_GRADIENT_STOP { position: ((from + at * (to - from)) / to) as f32, color: rgba(*c, alpha) }).collect();
                let stops = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
                let far = *to as f32;
                self.rt.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: pt(*x as f32, *y as f32), gradientOriginOffset: pt(0.0, 0.0), radiusX: far, radiusY: far }, None, &stops).ok()?.cast().ok()
            }
        }
    }
    unsafe fn shape(&self, s: &Shape, alpha: f64) -> Option<()> {
        let alpha = alpha * s.alpha;
        if alpha < 0.004 || s.line.len() < 2 { return None; }
        let g = self.d2d.CreatePathGeometry().ok()?;
        let sink = g.Open().ok()?;
        let line: Vec<D2D_POINT_2F> = s.line.iter().map(|&(x, y)| pt(x as f32, y as f32)).collect();
        sink.BeginFigure(line[0], if s.stroke.is_some() { D2D1_FIGURE_BEGIN_HOLLOW } else { D2D1_FIGURE_BEGIN_FILLED });
        sink.AddLines(&line[1..]);
        sink.EndFigure(if s.stroke.is_some() { D2D1_FIGURE_END_OPEN } else { D2D1_FIGURE_END_CLOSED });
        sink.Close().ok()?;
        let b = self.brush(&s.paint, alpha)?;
        match s.stroke { Some(w) => self.rt.DrawGeometry(&g, &b, w as f32, &self.stroke), None => self.rt.FillGeometry(&g, &b, None) }
        Some(())
    }
    unsafe fn layout(&self, words: &str, size: f32, weight: DWRITE_FONT_WEIGHT, max: f32) -> Option<(IDWriteTextLayout, DWRITE_TEXT_METRICS)> {
        let f = self.dw.CreateTextFormat(PCWSTR(self.family.as_ptr()), self.fonts.as_ref(), weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us")).ok()?;
        let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&f) { let _ = f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign); }
        let layout = self.dw.CreateTextLayout(&wide(words), &f, max, 40.0).ok()?;
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m).ok()?;
        Some((layout, m))
    }
    /// Words no wider than `max`: first a little smaller, down to `least`, then cut with an ellipsis. Kept for the next frame.
    unsafe fn text(&self, words: &str, size: f32, least: f32, weight: DWRITE_FONT_WEIGHT, max: f32) -> Option<Rc<Text>> {
        let key = (words.to_string(), (size * 2.0) as u32, weight.0, max as u32);
        if let Some(t) = self.texts.borrow().get(&key) { return Some(t.clone()); }
        let mut size = size;
        while size > least && self.layout(words, size, weight, 4000.0)?.1.width > max { size -= 0.5; }
        let (layout, m) = self.layout(words, size, weight, max)?;
        let (mut lines, mut n) = ([DWRITE_LINE_METRICS::default(); 2], 0);
        layout.GetLineMetrics(Some(&mut lines), &mut n).ok()?;
        // A digit's middle is .35 of the size above the line it stands on.
        let t = Rc::new(Text { layout, width: m.width, base: lines[0].baseline - 0.35 * size });
        let mut all = self.texts.borrow_mut();
        if all.len() > 24 { all.clear(); }
        all.insert(key, t.clone());
        Some(t)
    }
    /// Words with their middle at `y`, from `x` or (right) up to it.
    unsafe fn write(&self, t: &Text, x: f32, y: f32, right: bool, rgb: Rgb, alpha: f64) {
        if let Ok(b) = self.rt.CreateSolidColorBrush(&rgba(rgb, alpha), None) { self.rt.DrawTextLayout(pt(if right { x - t.width } else { x }, y - t.base), &t.layout, &b, D2D1_DRAW_TEXT_OPTIONS_NONE); }
    }
    /// A song's cover `2r` wide as a rounded square, its middle at `x`; a wide picture loses its sides. The last one is
    /// kept, so the old cover can leave while the new song is already on.
    unsafe fn picture(&self, song: u64, c: Option<&Cover>, x: f32, r: f32, px: f32, alpha: f64) -> Option<()> {
        let want = (2.0 * r * px).round().max(1.0) as u32;
        let known = self.cover.borrow().as_ref().is_some_and(|k| k.0 == song && k.1 == want);
        if let Some(c) = c.filter(|c| !known && c.song == song) {
            let fill = |p: crate::draw::Picture| { let (a, b) = (p.width.max(p.height), p.width.min(p.height).max(1)); if b < want { crate::draw::decode(&c.bytes, (want as f32 * a as f32 / b as f32).ceil() as u32).ok() } else { Some(p) } };
            let bitmap = crate::draw::decode(&c.bytes, want).ok().and_then(fill).and_then(|p| {
                let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
                self.rt.CreateBitmap(D2D_SIZE_U { width: p.width, height: p.height }, Some(p.bgra.as_ptr() as _), p.width * 4, &props).ok()
            });
            *self.cover.borrow_mut() = Some((c.song, want, bitmap));
        }
        let cover = self.cover.borrow();
        let bitmap = cover.as_ref().filter(|k| k.0 == song)?.2.as_ref()?;
        let size = bitmap.GetSize();
        let k = 2.0 * r / size.width.min(size.height).max(1.0);
        let props = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
        let b = self.rt.CreateBitmapBrush(bitmap, Some(&props), None).ok()?;
        b.SetTransform(&mul(scale(k, k), translate(x - size.width * k / 2.0, -size.height * k / 2.0)));
        b.SetOpacity(alpha as f32);
        let shape = |inset: f32| D2D1_ROUNDED_RECT { rect: rect(x - r + inset, inset - r, x + r - inset, r - inset), radiusX: r * 0.42 - inset, radiusY: r * 0.42 - inset };
        self.rt.FillRoundedRectangle(&shape(0.0), &b);
        // A hair line, so that a black cover still has an edge.
        if let Ok(b) = self.rt.CreateSolidColorBrush(&rgba(WHITE, alpha * 0.16), None) { self.rt.DrawRoundedRectangle(&shape(0.5), &b, 1.0, None); }
        Some(())
    }
    /// One side of the notch; returns how much room it took.
    unsafe fn side(&self, m: &Mascot, side: &Side, w: &World, right: bool, f: &Face, alpha: f64, room: f32) -> Option<f32> {
        let x = if right { END - if f.recording { 20.0 } else { 0.0 } } else { START };
        let a = alpha * side.alpha;
        let weight = if side.heavy { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_MEDIUM };
        let rgb = if side.amber { AMBER } else { WHITE };
        match side.kind {
            Kind::Nothing => Some(0.0),
            Kind::Words => {
                let max = if right { MOST } else { room - START };
                let two = !side.b.is_empty();
                let first = self.text(&side.a, side.size, 13.0, weight, max)?;
                self.write(&first, x, if two { -8.0 } else { 0.0 }, right, rgb, a);
                let mut width = first.width;
                if two { let second = self.text(&side.b, 12.0, 12.0, DWRITE_FONT_WEIGHT_NORMAL, max)?; self.write(&second, x, 9.0, right, WHITE, a * 0.58); width = width.max(second.width); }
                Some(width)
            }
            Kind::Weather(sky) => {
                let t = self.text(&side.a, side.size, side.size, weight, MOST)?;
                self.write(&t, x, 0.0, right, WHITE, a);
                for s in weather_icon(sky, (x - t.width - 13.0) as f64, 1.0, a) { self.shape(&s, 1.0); }
                Some(t.width + 21.0)
            }
            Kind::Cover => { self.picture(side.topic, w.cover.as_deref(), x - 18.0, 18.0, f.px, alpha); Some(36.0) }
            Kind::Bars => { let mid = (x - 8.75) as f64; for mut s in bars(m.clock(), a) { for p in &mut s.line { p.0 += mid; } self.shape(&s, 1.0); } Some(17.5) }
            Kind::Ring => { for s in ring((x - 12.0) as f64, side.part, rgb, a) { self.shape(&s, 1.0); } Some(24.0) }
        }
    }
    pub unsafe fn mascot(&self, m: &Mascot, w: &World, base: Matrix3x2, f: Face) {
        let (pop, pop_y, pop_a) = m.pop();
        let alpha = (f.alpha * pop_a) as f64;
        if alpha < 0.01 { return; }
        let mid = mul(translate(0.0, 32.0 + f.dy), base);
        // The information, quieter than the mascot: it comes out from behind the head and goes back there.
        let sides = alpha * f.sides as f64;
        if sides > 0.01 {
            let mut room = END;
            for (i, slot) in m.slots.iter().enumerate().rev() {
                let k = slot.shown();
                if k < 0.01 { continue; }
                let right = i == 1;
                let dx = if right { 10.0 } else { -10.0 } * (1.0 - k as f32);
                self.rt.SetTransform(&mul(translate(dx, 0.0), mid));
                let took = self.side(m, &slot.side, w, right, &f, sides * k, room).unwrap_or(0.0);
                if right { room = END - took - if f.recording { 30.0 } else { 10.0 }; }
            }
        }
        let face = mul(mul(scale(pop * f.grow, pop * f.grow), translate(m.x() as f32 * f.seat, pop_y)), mid);
        self.rt.SetTransform(&face);
        if f.beside > 0.01 { for s in m.floating() { self.shape(&s, alpha * f.beside as f64); } }
        for s in m.shapes() { self.shape(&s, alpha); }
        self.rt.SetTransform(&base);
    }
}

#[cfg(all(test, win))]
mod tests {
    use super::*;
    use super::super::{mascot::Look, senses::{Game, Media, Sky}};
    use std::{sync::Arc, time::{Duration, Instant}};
    use windows::Win32::{Foundation::RECT, Graphics::{Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Gdi::*}};

    /// A picture in memory with a pen for it, `k` device pixels to a notch px.
    struct Sheet { w: i32, h: i32, bits: *mut u8, rt: ID2D1DCRenderTarget, pen: Pen }
    unsafe fn sheet(w: i32, h: i32) -> Sheet {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
        let rt = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() }).unwrap();
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let (dc, mut bits) = (CreateCompatibleDC(None), std::ptr::null_mut());
        let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        SelectObject(dc, dib);
        rt.BindDC(dc, &RECT { left: 0, top: 0, right: w, bottom: h }).unwrap();
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
        let fonts = crate::draw::poppins(&dw);
        let family: Vec<u16> = wide(if fonts.is_some() { "Poppins" } else { "Segoe UI" }).into_iter().chain([0]).collect();
        let stroke = d2d.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0 }, None).unwrap();
        let pen = Pen::new(&rt, &d2d, &dw, &fonts, &family, &stroke).unwrap();
        Sheet { w, h, bits: bits as _, rt, pen }
    }
    impl Sheet {
        unsafe fn pixel(&self, x: i32, y: i32) -> [u8; 4] { std::ptr::read(self.bits.add(((y * self.w + x) * 4) as usize) as *const [u8; 4]) }
        /// Lit pixels in a part of the picture.
        unsafe fn lit(&self, x: std::ops::Range<i32>, y: std::ops::Range<i32>) -> usize { x.flat_map(|x| y.clone().map(move |y| (x, y))).filter(|&(x, y)| self.pixel(x, y)[..3].iter().any(|c| *c > 60)).count() }
        unsafe fn save(&self, file: &str) {
            let n = (self.w * self.h * 4) as usize;
            let mut out = b"BM".to_vec();
            out.extend((54 + n as u32).to_le_bytes()); out.extend([0; 4]); out.extend(54u32.to_le_bytes()); out.extend(40u32.to_le_bytes()); out.extend(self.w.to_le_bytes()); out.extend((-self.h).to_le_bytes());
            out.extend(1u16.to_le_bytes()); out.extend(32u16.to_le_bytes()); out.extend([0; 24]);
            out.extend(std::slice::from_raw_parts(self.bits, n));
            std::fs::write(file, out).unwrap();
        }
    }
    /// A square test cover: two colours, as a bitmap file.
    fn cover(song: u64) -> Arc<Cover> {
        let mut bytes = b"BM".to_vec();
        bytes.extend((54u32 + 64 * 64 * 4).to_le_bytes()); bytes.extend([0; 4]); bytes.extend(54u32.to_le_bytes()); bytes.extend(40u32.to_le_bytes()); bytes.extend(64i32.to_le_bytes()); bytes.extend(64i32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes()); bytes.extend(32u16.to_le_bytes()); bytes.extend([0; 24]);
        for y in 0..64 { for x in 0..64 { bytes.extend(if x + y < 64 { [200u8, 90, 40, 255] } else { [60u8, 60, 230, 255] }); } }
        Arc::new(Cover { song, bytes })
    }
    fn worlds() -> Vec<(&'static str, World, Option<f64>)> {
        let base = World { hour: 11, time: "11:42".into(), date: "Sun, 20 Dec".into(), weather: Some((29, Sky::Rain)), ..Default::default() };
        let play = |song, film, title: &str, artist: &str, art: bool| World { song, media: Some(Media { film, title: title.into(), artist: artist.into(), time: Some((3000.0, 6120.0, Instant::now())) }), cover: art.then(|| cover(song)), ..base.clone() };
        vec![
            ("idle", base.clone(), None), ("sun", World { weather: Some((31, Sky::Sun)), ..base.clone() }, None), ("partly", World { weather: Some((27, Sky::Partly)), ..base.clone() }, None), ("no weather", World { weather: None, ..base.clone() }, None),
            ("new song", play(1 << 33, false, "Sky Over The Harbour", "The Lanterns", true), None), ("music", play(1 << 34, false, "Short", "Someone", true), None), ("music, no cover", play(1 << 35, false, "Short", "Someone", false), None), ("music and timer", play(1 << 36, false, "Short", "Someone", true), Some(754.0)),
            ("film", play(1 << 37, true, "A Very Long Film Title: The Return", "", false), None), ("game", World { game: Some(Game { name: "Counter-Strike 2".into(), since: Instant::now() - Duration::from_secs(1600) }), ..base.clone() }, None),
            ("timer", base.clone(), Some(1499.0)), ("timer ends", base.clone(), Some(3.0)), ("sleep", World { unused: true, ..base }, None),
        ]
    }
    /// Every scene with both heads, without and with the recording dot. SORA_SHEET=<file.bmp> keeps the picture to look at.
    #[test]
    fn every_scene_draws_its_head_and_its_sides() { unsafe {
        let k = std::env::var("SORA_SCALE").ok().and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0);
        let all = worlds();
        let (cw, ch) = ((304.0 * k) as i32, (74.0 * k) as i32);
        let s = sheet(cw * 4, ch * all.len() as i32);
        s.rt.BeginDraw();
        s.rt.Clear(Some(&rgba([70.0, 78.0, 92.0], 1.0)));
        for (row, (name, w, timer)) in all.iter().enumerate() {
            for col in 0..4 {
                let mut m = Mascot::new(99, Look { square: col % 2 == 1 });
                m.call(); m.dismiss();
                let secs = if *name == "new song" { 1.6 } else { 6.0 };
                for _ in 0..(secs * 60.0) as usize { m.step(1.0 / 60.0, w, *timer, false); }
                let base = mul(scale(k, k), translate((col * cw) as f32 + 152.0 * k, (row as i32 * ch) as f32));
                s.rt.SetTransform(&base);
                let black = s.rt.CreateSolidColorBrush(&rgba([5.0, 5.0, 6.0], 1.0), None).unwrap();
                s.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(-146.0, 0.0, 146.0, 64.0), radiusX: 20.0, radiusY: 20.0 }, &black);
                s.rt.PushAxisAlignedClip(&rect(-146.0, 0.0, 146.0, 64.0), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                s.pen.mascot(&m, w, base, Face { alpha: 1.0, grow: 1.0, dy: 0.0, beside: 1.0, seat: 1.0, sides: 1.0, recording: col > 1, px: k });
                s.rt.PopAxisAlignedClip();
            }
        }
        s.rt.EndDraw(None, None).unwrap();
        if let Ok(file) = std::env::var("SORA_SHEET") { s.save(&file); }
        if k == 1.0 { for (row, (name, ..)) in all.iter().enumerate() {
            let y = row as i32 * ch + 4..row as i32 * ch + 60;
            // The head's eyes, glasses or headphones; the words next to it (none asleep); the right end.
            let lit = [s.lit(10..92, y.clone()), s.lit(96..230, y.clone()), s.lit(236..278, y.clone())];
            assert!(lit[0] > 20 && (lit[1] > 20 || *name == "sleep") && (lit[2] > 20 || *name == "no weather"), "{name} {lit:?}");
        } }
    } }
}
