//! The part of Direct2D the notch draws with (win/notch_ui.rs, win/mascot_draw.rs, win/draw.rs), drawn in memory: paths,
//! discs, rounded rectangles and words, in flat colours, radial gradients and pictures, with antialiased edges. No Mac
//! call in here, so tools/notch-sheet compares it with the real Direct2D on a Windows PC, pixel by pixel.
//! Pixels are BGRA with premultiplied alpha, top row first, as on Windows.
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, clippy::too_many_arguments)]
use std::{cell::{Cell, RefCell}, rc::Rc};
use super::{core::Result, write::{IDWriteTextLayout, Words}, Matrix3x2, RECT};

// ---------------------------------------------------------------- plain types and constants
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct D2D_POINT_2F { pub x: f32, pub y: f32 }
#[derive(Clone, Copy, Default, Debug)]
pub struct D2D_RECT_F { pub left: f32, pub top: f32, pub right: f32, pub bottom: f32 }
#[derive(Clone, Copy, Default, Debug)]
pub struct D2D_SIZE_F { pub width: f32, pub height: f32 }
#[derive(Clone, Copy, Default, Debug)]
pub struct D2D_SIZE_U { pub width: u32, pub height: u32 }
#[derive(Clone, Copy, Default, Debug)]
pub struct D2D1_COLOR_F { pub r: f32, pub g: f32, pub b: f32, pub a: f32 }
/// An enum of Direct2D's: its type and its values.
macro_rules! values { ($($t:ident { $($v:ident = $n:expr),* })*) => { $(#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)] pub struct $t(pub i32); $(pub const $v: $t = $t($n);)*)* } }
values! {
    D2D1_FACTORY_TYPE { D2D1_FACTORY_TYPE_SINGLE_THREADED = 0 }
    D2D1_RENDER_TARGET_TYPE { D2D1_RENDER_TARGET_TYPE_SOFTWARE = 1 }
    D2D1_RENDER_TARGET_USAGE { D2D1_RENDER_TARGET_USAGE_NONE = 0 }
    D2D1_FEATURE_LEVEL { D2D1_FEATURE_LEVEL_DEFAULT = 0 }
    D2D1_ALPHA_MODE { D2D1_ALPHA_MODE_PREMULTIPLIED = 1 }
    DXGI_FORMAT { DXGI_FORMAT_B8G8R8A8_UNORM = 87 }
    D2D1_CAP_STYLE { D2D1_CAP_STYLE_ROUND = 2 }
    D2D1_LINE_JOIN { D2D1_LINE_JOIN_ROUND = 2 }
    D2D1_DASH_STYLE { D2D1_DASH_STYLE_SOLID = 0 }
    D2D1_TEXT_ANTIALIAS_MODE { D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE = 2 }
    D2D1_ANTIALIAS_MODE { D2D1_ANTIALIAS_MODE_PER_PRIMITIVE = 0, D2D1_ANTIALIAS_MODE_ALIASED = 1 }
    D2D1_FIGURE_BEGIN { D2D1_FIGURE_BEGIN_FILLED = 0, D2D1_FIGURE_BEGIN_HOLLOW = 1 }
    D2D1_FIGURE_END { D2D1_FIGURE_END_OPEN = 0, D2D1_FIGURE_END_CLOSED = 1 }
    D2D1_FILL_MODE { D2D1_FILL_MODE_ALTERNATE = 0, D2D1_FILL_MODE_WINDING = 1 }
    D2D1_SWEEP_DIRECTION { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE = 0, D2D1_SWEEP_DIRECTION_CLOCKWISE = 1 }
    D2D1_ARC_SIZE { D2D1_ARC_SIZE_SMALL = 0, D2D1_ARC_SIZE_LARGE = 1 }
    D2D1_GAMMA { D2D1_GAMMA_2_2 = 0 }
    D2D1_EXTEND_MODE { D2D1_EXTEND_MODE_CLAMP = 0 }
    D2D1_BITMAP_INTERPOLATION_MODE { D2D1_BITMAP_INTERPOLATION_MODE_LINEAR = 1 }
    D2D1_DRAW_TEXT_OPTIONS { D2D1_DRAW_TEXT_OPTIONS_NONE = 0 }
}
#[derive(Clone, Copy, Default)]
pub struct D2D1_PIXEL_FORMAT { pub format: DXGI_FORMAT, pub alphaMode: D2D1_ALPHA_MODE }
#[derive(Clone, Copy, Default)]
pub struct D2D1_RENDER_TARGET_PROPERTIES { pub r#type: D2D1_RENDER_TARGET_TYPE, pub pixelFormat: D2D1_PIXEL_FORMAT, pub dpiX: f32, pub dpiY: f32, pub usage: D2D1_RENDER_TARGET_USAGE, pub minLevel: D2D1_FEATURE_LEVEL }
#[derive(Clone, Copy, Default)]
pub struct D2D1_STROKE_STYLE_PROPERTIES { pub startCap: D2D1_CAP_STYLE, pub endCap: D2D1_CAP_STYLE, pub dashCap: D2D1_CAP_STYLE, pub lineJoin: D2D1_LINE_JOIN, pub miterLimit: f32, pub dashStyle: D2D1_DASH_STYLE, pub dashOffset: f32 }
#[derive(Clone, Copy, Default)]
pub struct D2D1_ROUNDED_RECT { pub rect: D2D_RECT_F, pub radiusX: f32, pub radiusY: f32 }
#[derive(Clone, Copy, Default)]
pub struct D2D1_ELLIPSE { pub point: D2D_POINT_2F, pub radiusX: f32, pub radiusY: f32 }
#[derive(Clone, Copy, Default)]
pub struct D2D1_ARC_SEGMENT { pub point: D2D_POINT_2F, pub size: D2D_SIZE_F, pub rotationAngle: f32, pub sweepDirection: D2D1_SWEEP_DIRECTION, pub arcSize: D2D1_ARC_SIZE }
#[derive(Clone, Copy, Default)]
pub struct D2D1_BEZIER_SEGMENT { pub point1: D2D_POINT_2F, pub point2: D2D_POINT_2F, pub point3: D2D_POINT_2F }
#[derive(Clone, Copy, Default)]
pub struct D2D1_QUADRATIC_BEZIER_SEGMENT { pub point1: D2D_POINT_2F, pub point2: D2D_POINT_2F }
#[derive(Clone, Copy, Default)]
pub struct D2D1_GRADIENT_STOP { pub position: f32, pub color: D2D1_COLOR_F }
#[derive(Clone, Copy, Default)]
pub struct D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { pub center: D2D_POINT_2F, pub gradientOriginOffset: D2D_POINT_2F, pub radiusX: f32, pub radiusY: f32 }
#[derive(Clone, Copy, Default)]
pub struct D2D1_BITMAP_PROPERTIES { pub pixelFormat: D2D1_PIXEL_FORMAT, pub dpiX: f32, pub dpiY: f32 }
#[derive(Clone, Copy, Default)]
pub struct D2D1_BITMAP_BRUSH_PROPERTIES { pub extendModeX: D2D1_EXTEND_MODE, pub extendModeY: D2D1_EXTEND_MODE, pub interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE }

// ---------------------------------------------------------------- transforms (row vectors, as Direct2D uses them)
type P = (f32, f32);
fn apply(m: &Matrix3x2, p: P) -> P { (p.0 * m.M11 + p.1 * m.M21 + m.M31, p.0 * m.M12 + p.1 * m.M22 + m.M32) }
fn then(a: &Matrix3x2, b: &Matrix3x2) -> Matrix3x2 {
    Matrix3x2 { M11: a.M11 * b.M11 + a.M12 * b.M21, M12: a.M11 * b.M12 + a.M12 * b.M22, M21: a.M21 * b.M11 + a.M22 * b.M21, M22: a.M21 * b.M12 + a.M22 * b.M22, M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31, M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32 }
}
fn inverse(m: &Matrix3x2) -> Option<Matrix3x2> {
    let det = m.M11 * m.M22 - m.M12 * m.M21;
    if det.abs() < 1e-12 { return None; }
    let (a, b, c, d) = (m.M22 / det, -m.M12 / det, -m.M21 / det, m.M11 / det);
    Some(Matrix3x2 { M11: a, M12: b, M21: c, M22: d, M31: -(m.M31 * a + m.M32 * c), M32: -(m.M31 * b + m.M32 * d) })
}
const ONE: Matrix3x2 = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 };
/// How much a transform enlarges (the notch only ever scales evenly).
fn grows(m: &Matrix3x2) -> f32 { (m.M11 * m.M22 - m.M12 * m.M21).abs().sqrt() }

// ---------------------------------------------------------------- the factory, paths
#[derive(Clone)]
pub struct ID2D1Factory;
#[derive(Clone)]
pub struct ID2D1StrokeStyle;
pub fn D2D1CreateFactory(_: D2D1_FACTORY_TYPE, _: Option<()>) -> Result<ID2D1Factory> { Ok(ID2D1Factory) }
impl ID2D1Factory {
    pub fn CreateDCRenderTarget(&self, _: &D2D1_RENDER_TARGET_PROPERTIES) -> Result<ID2D1DCRenderTarget> { Ok(ID2D1DCRenderTarget(Rc::new(Target { surface: Default::default(), transform: Cell::new(ONE), dpi: Cell::new(1.0), clips: Default::default() }))) }
    pub fn CreateStrokeStyle(&self, _: &D2D1_STROKE_STYLE_PROPERTIES, _: Option<&[f32]>) -> Result<ID2D1StrokeStyle> { Ok(ID2D1StrokeStyle) }
    pub fn CreatePathGeometry(&self) -> Result<ID2D1PathGeometry> { Ok(Default::default()) }
}
/// A stroke style is given or left out. Every line here is drawn with round ends and corners: the notch leaves the style
/// out only for closed, smooth outlines, where that makes no difference.
pub trait StrokeStyle {}
impl StrokeStyle for &ID2D1StrokeStyle {}
impl StrokeStyle for Option<&ID2D1StrokeStyle> {}

/// One figure of a path, its curves already cut into short lines.
#[derive(Clone, Default)]
struct Figure { line: Vec<P>, filled: bool, closed: bool }
#[derive(Default)]
struct Path { figures: Vec<Figure>, winding: bool }
#[derive(Clone, Default)]
pub struct ID2D1PathGeometry(Rc<RefCell<Path>>);
pub struct ID2D1GeometrySink(Rc<RefCell<Path>>);
impl ID2D1PathGeometry { pub fn Open(&self) -> Result<ID2D1GeometrySink> { Ok(ID2D1GeometrySink(self.0.clone())) } }
/// How far (in the path's own units) a cut curve may lie from the true one: the largest scale here is about 5.
const FLAT: f32 = 0.012;
/// Points along part of an ellipse around (0, 0), from angle `a` over `sweep` (radians), without the first one.
fn around(rx: f32, ry: f32, a: f32, sweep: f32) -> impl Iterator<Item = P> {
    let r = rx.max(ry).max(0.01);
    let step = 2.0 * (1.0 - (FLAT / r).min(0.5)).acos();
    let n = (sweep.abs() / step).ceil().clamp(1.0, 720.0) as usize;
    (1..=n).map(move |i| { let t = a + sweep * i as f32 / n as f32; (rx * t.cos(), ry * t.sin()) })
}
impl ID2D1GeometrySink {
    fn last(&self) -> P { self.0.borrow().figures.last().and_then(|f| f.line.last().copied()).unwrap_or_default() }
    fn add(&self, p: P) { if let Some(f) = self.0.borrow_mut().figures.last_mut() { f.line.push(p); } }
    pub fn SetFillMode(&self, mode: D2D1_FILL_MODE) { self.0.borrow_mut().winding = mode == D2D1_FILL_MODE_WINDING; }
    pub fn BeginFigure(&self, p: D2D_POINT_2F, begin: D2D1_FIGURE_BEGIN) { self.0.borrow_mut().figures.push(Figure { line: vec![(p.x, p.y)], filled: begin == D2D1_FIGURE_BEGIN_FILLED, closed: false }); }
    pub fn EndFigure(&self, end: D2D1_FIGURE_END) { if let Some(f) = self.0.borrow_mut().figures.last_mut() { f.closed = end == D2D1_FIGURE_END_CLOSED; } }
    pub fn Close(&self) -> Result<()> { Ok(()) }
    pub fn AddLine(&self, p: D2D_POINT_2F) { self.add((p.x, p.y)); }
    pub fn AddLines(&self, points: &[D2D_POINT_2F]) { for p in points { self.AddLine(*p); } }
    pub fn AddBezier(&self, b: &D2D1_BEZIER_SEGMENT) {
        let (p0, p1, p2, p3) = (self.last(), (b.point1.x, b.point1.y), (b.point2.x, b.point2.y), (b.point3.x, b.point3.y));
        // The error of n even pieces is at most sqrt(3)/18 * 6 * (the largest second difference) / n^2.
        let bend = |a: P, b: P, c: P| (a.0 - 2.0 * b.0 + c.0).hypot(a.1 - 2.0 * b.1 + c.1);
        let n = (0.58 * bend(p0, p1, p2).max(bend(p1, p2, p3)) / FLAT).sqrt().ceil().clamp(1.0, 96.0) as usize;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.add((a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1));
        }
    }
    pub fn AddQuadraticBezier(&self, b: &D2D1_QUADRATIC_BEZIER_SEGMENT) {
        let (p, q, e) = (self.last(), b.point1, b.point2);
        let third = |a: f32, b: f32| a + (b - a) * 2.0 / 3.0;
        self.AddBezier(&D2D1_BEZIER_SEGMENT { point1: D2D_POINT_2F { x: third(p.0, q.x), y: third(p.1, q.y) }, point2: D2D_POINT_2F { x: third(e.x, q.x), y: third(e.y, q.y) }, point3: e });
    }
    /// An arc from its two ends (SVG's rules, F.6.5 in the SVG 1.1 specification).
    pub fn AddArc(&self, s: &D2D1_ARC_SEGMENT) {
        let (from, to) = (self.last(), (s.point.x, s.point.y));
        let (mut rx, mut ry) = (s.size.width.abs(), s.size.height.abs());
        if rx < 1e-6 || ry < 1e-6 || from == to { self.add(to); return; }
        let (sin, cos) = s.rotationAngle.to_radians().sin_cos();
        let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
        let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
        let over = (x / rx).powi(2) + (y / ry).powi(2);
        if over > 1.0 { rx *= over.sqrt(); ry *= over.sqrt(); }
        let clockwise = s.sweepDirection == D2D1_SWEEP_DIRECTION_CLOCKWISE;
        let (a, b) = ((rx * y).powi(2) + (ry * x).powi(2), (rx * ry).powi(2));
        let k = ((b - a).max(0.0) / a.max(1e-12)).sqrt() * if (s.arcSize == D2D1_ARC_SIZE_LARGE) == clockwise { -1.0 } else { 1.0 };
        let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
        let start = ((y - cy) / ry).atan2((x - cx) / rx);
        let mut sweep = ((-y - cy) / ry).atan2((-x - cx) / rx) - start;
        if clockwise && sweep < 0.0 { sweep += std::f32::consts::TAU; } else if !clockwise && sweep > 0.0 { sweep -= std::f32::consts::TAU; }
        let mid = ((from.0 + to.0) / 2.0 + cos * cx - sin * cy, (from.1 + to.1) / 2.0 + sin * cx + cos * cy);
        for (x, y) in around(rx, ry, start, sweep) { self.add((mid.0 + cos * x - sin * y, mid.1 + sin * x + cos * y)); }
        if let Some(f) = self.0.borrow_mut().figures.last_mut() { if let Some(p) = f.line.last_mut() { *p = to; } }
    }
}

// ---------------------------------------------------------------- brushes and pictures
struct Pixels { w: u32, h: u32, bgra: Vec<u8> }
#[derive(Clone)]
pub struct ID2D1Bitmap(Rc<Pixels>);
impl ID2D1Bitmap {
    pub fn GetSize(&self) -> D2D_SIZE_F { D2D_SIZE_F { width: self.0.w as f32, height: self.0.h as f32 } }
    pub fn GetPixelSize(&self) -> D2D_SIZE_U { D2D_SIZE_U { width: self.0.w, height: self.0.h } }
}
#[derive(Clone)]
pub struct ID2D1GradientStopCollection(Rc<Vec<D2D1_GRADIENT_STOP>>);
enum Paint { Flat(D2D1_COLOR_F), Radial(D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, Rc<Vec<D2D1_GRADIENT_STOP>>), Picture(Rc<Pixels>) }
struct Brush { paint: Paint, transform: Cell<Matrix3x2>, opacity: Cell<f32> }
#[derive(Clone)]
pub struct ID2D1Brush(Rc<Brush>);
pub type ID2D1SolidColorBrush = ID2D1Brush;
pub type ID2D1RadialGradientBrush = ID2D1Brush;
pub type ID2D1BitmapBrush = ID2D1Brush;
impl ID2D1Brush {
    fn new(paint: Paint) -> Self { Self(Rc::new(Brush { paint, transform: Cell::new(ONE), opacity: Cell::new(1.0) })) }
    pub fn SetTransform(&self, m: &Matrix3x2) { self.0.transform.set(*m); }
    pub fn SetOpacity(&self, a: f32) { self.0.opacity.set(a); }
    /// Its colour (premultiplied b, g, r, a) at each pixel, once the shape's own transform (to pixels) is known.
    fn shader(&self, world: &Matrix3x2) -> Box<dyn Fn(i32, i32) -> [f32; 4] + '_> {
        let k = self.0.opacity.get().clamp(0.0, 1.0);
        let flat = move |c: D2D1_COLOR_F| { let a = c.a.clamp(0.0, 1.0) * k; [c.b * a, c.g * a, c.r * a, a] };
        let back = inverse(&then(&self.0.transform.get(), world)).unwrap_or(ONE);
        match &self.0.paint {
            Paint::Flat(c) => { let c = flat(*c); Box::new(move |_, _| c) }
            Paint::Radial(p, stops) => Box::new(move |x, y| {
                let (u, v) = apply(&back, (x as f32 + 0.5, y as f32 + 0.5));
                let at = ((u - p.center.x) / p.radiusX).hypot((v - p.center.y) / p.radiusY);
                let Some(next) = stops.iter().position(|s| s.position >= at) else { return stops.last().map_or([0.0; 4], |s| flat(s.color)) };
                if next == 0 { return flat(stops[0].color); }
                let (a, b) = (&stops[next - 1], &stops[next]);
                let t = (at - a.position) / (b.position - a.position).max(1e-6);
                let mix = |a: f32, b: f32| a + (b - a) * t;
                flat(D2D1_COLOR_F { r: mix(a.color.r, b.color.r), g: mix(a.color.g, b.color.g), b: mix(a.color.b, b.color.b), a: mix(a.color.a, b.color.a) })
            }),
            Paint::Picture(p) => Box::new(move |x, y| {
                let (u, v) = apply(&back, (x as f32 + 0.5, y as f32 + 0.5));
                let (u, v) = ((u - 0.5).clamp(0.0, p.w as f32 - 1.0), (v - 0.5).clamp(0.0, p.h as f32 - 1.0));
                let (x0, y0) = (u as usize, v as usize);
                let (x1, y1) = ((x0 + 1).min(p.w as usize - 1), (y0 + 1).min(p.h as usize - 1));
                let (fx, fy) = (u - x0 as f32, v - y0 as f32);
                let at = |x: usize, y: usize, c: usize| p.bgra[(y * p.w as usize + x) * 4 + c] as f32 / 255.0;
                std::array::from_fn(|c| k * ((at(x0, y0, c) * (1.0 - fx) + at(x1, y0, c) * fx) * (1.0 - fy) + (at(x0, y1, c) * (1.0 - fx) + at(x1, y1, c) * fx) * fy))
            }),
        }
    }
}

// ---------------------------------------------------------------- the target
#[derive(Default)]
struct Surface { w: i32, h: i32, bgra: Vec<u8> }
struct Target { surface: RefCell<Surface>, transform: Cell<Matrix3x2>, dpi: Cell<f32>, clips: RefCell<Vec<[f32; 4]>> }
#[derive(Clone)]
pub struct ID2D1DCRenderTarget(Rc<Target>);
pub type ID2D1RenderTarget = ID2D1DCRenderTarget;
/// Lines looked at in one row of pixels: the steps of a level edge's softness.
const ROWS: usize = 16;
impl ID2D1DCRenderTarget {
    /// A clear picture of this size (Direct2D's BindDC to a new bitmap).
    pub fn resize(&self, (w, h): (i32, i32)) { *self.0.surface.borrow_mut() = Surface { w, h, bgra: vec![0; (w.max(0) * h.max(0) * 4) as usize] }; }
    /// A part of the picture (left, top, width, height), its rows copied out.
    pub fn copy(&self, (x, y, w, h): (i32, i32, i32, i32)) -> Vec<u8> {
        let s = self.0.surface.borrow();
        let mut out = Vec::with_capacity((w * h * 4).max(0) as usize);
        for row in y..y + h { let at = ((row * s.w + x) * 4) as usize; out.extend_from_slice(&s.bgra[at..at + (w * 4) as usize]); }
        out
    }
    pub fn size(&self) -> (i32, i32) { let s = self.0.surface.borrow(); (s.w, s.h) }
    pub fn SetDpi(&self, x: f32, _: f32) { self.0.dpi.set(x / 96.0); }
    pub fn SetTextAntialiasMode(&self, _: D2D1_TEXT_ANTIALIAS_MODE) {}
    pub fn BeginDraw(&self) { self.0.clips.borrow_mut().clear(); }
    pub fn EndDraw(&self, _: Option<*mut u64>, _: Option<*mut u64>) -> Result<()> { Ok(()) }
    pub fn SetTransform(&self, m: &Matrix3x2) { self.0.transform.set(*m); }
    pub fn GetTransform(&self, m: &mut Matrix3x2) { *m = self.0.transform.get(); }
    /// From what is being drawn to pixels.
    fn world(&self) -> Matrix3x2 { let k = self.0.dpi.get(); then(&self.0.transform.get(), &Matrix3x2 { M11: k, M22: k, ..Default::default() }) }
    /// What may be drawn on now: left, top, right, bottom in pixels.
    fn clip(&self) -> [f32; 4] { self.0.clips.borrow().last().copied().unwrap_or_else(|| { let s = self.0.surface.borrow(); [0.0, 0.0, s.w as f32, s.h as f32] }) }
    pub fn PushAxisAlignedClip(&self, r: &D2D_RECT_F, mode: D2D1_ANTIALIAS_MODE) {
        let m = self.world();
        let (a, b) = (apply(&m, (r.left, r.top)), apply(&m, (r.right, r.bottom)));
        let mut c = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
        if mode == D2D1_ANTIALIAS_MODE_ALIASED { c = c.map(f32::round); }
        let o = self.clip();
        self.0.clips.borrow_mut().push([c[0].max(o[0]), c[1].max(o[1]), c[2].min(o[2]), c[3].min(o[3])]);
    }
    pub fn PopAxisAlignedClip(&self) { self.0.clips.borrow_mut().pop(); }
    pub fn Clear(&self, c: Option<&D2D1_COLOR_F>) {
        let c = c.copied().unwrap_or_default();
        let px = [c.b * c.a, c.g * c.a, c.r * c.a, c.a].map(|v| (v * 255.0).round() as u8);
        let k = self.clip();
        let mut s = self.0.surface.borrow_mut();
        let (x0, x1) = ((k[0].round().max(0.0) as i32).min(s.w), (k[2].round().max(0.0) as i32).min(s.w));
        for y in (k[1].round().max(0.0) as i32)..(k[3].round() as i32).min(s.h) {
            if x1 <= x0 { break; }
            let at = ((y * s.w + x0) * 4) as usize;
            let row = &mut s.bgra[at..at + ((x1 - x0) * 4) as usize];
            if px == [0; 4] { row.fill(0); } else { for p in row.chunks_exact_mut(4) { p.copy_from_slice(&px); } }
        }
    }
    pub fn CreateSolidColorBrush(&self, c: &D2D1_COLOR_F, _: Option<()>) -> Result<ID2D1SolidColorBrush> { Ok(ID2D1Brush::new(Paint::Flat(*c))) }
    pub fn CreateGradientStopCollection(&self, stops: &[D2D1_GRADIENT_STOP], _: D2D1_GAMMA, _: D2D1_EXTEND_MODE) -> Result<ID2D1GradientStopCollection> { Ok(ID2D1GradientStopCollection(Rc::new(stops.to_vec()))) }
    pub fn CreateRadialGradientBrush(&self, p: &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, _: Option<()>, stops: &ID2D1GradientStopCollection) -> Result<ID2D1RadialGradientBrush> { Ok(ID2D1Brush::new(Paint::Radial(*p, stops.0.clone()))) }
    /// # Safety
    /// `data` holds `size.height` rows of `pitch` bytes.
    pub unsafe fn CreateBitmap(&self, size: D2D_SIZE_U, data: Option<*const std::ffi::c_void>, pitch: u32, _: &D2D1_BITMAP_PROPERTIES) -> Result<ID2D1Bitmap> {
        let bytes = data.filter(|_| size.width > 0 && size.height > 0 && pitch >= size.width * 4).ok_or(super::core::Error("no picture"))?;
        let mut bgra = Vec::with_capacity((size.width * size.height * 4) as usize);
        for y in 0..size.height as usize { bgra.extend_from_slice(std::slice::from_raw_parts((bytes as *const u8).add(y * pitch as usize), size.width as usize * 4)); }
        Ok(ID2D1Bitmap(Rc::new(Pixels { w: size.width, h: size.height, bgra })))
    }
    pub fn CreateBitmapBrush(&self, b: &ID2D1Bitmap, _: Option<&D2D1_BITMAP_BRUSH_PROPERTIES>, _: Option<()>) -> Result<ID2D1BitmapBrush> { Ok(ID2D1Brush::new(Paint::Picture(b.0.clone()))) }

    // ---- drawing
    /// One row of the picture: how much of each pixel from `x0` on is covered, in this brush's colours.
    fn blend(s: &mut Surface, clip: &[f32; 4], y: i32, x0: i32, cover: &[f32], shade: &dyn Fn(i32, i32) -> [f32; 4]) {
        let part = |at: i32, from: f32, to: f32| (to.min(at as f32 + 1.0) - from.max(at as f32)).clamp(0.0, 1.0);
        let row = part(y, clip[1], clip[3]);
        if row <= 0.0 { return; }
        let at = ((y * s.w + x0) * 4) as usize;
        for (i, (p, c)) in s.bgra[at..at + cover.len() * 4].chunks_exact_mut(4).zip(cover).enumerate() {
            if *c < 1.0 / 512.0 { continue; }
            let x = x0 + i as i32;
            let k = c.min(1.0) * row * part(x, clip[0], clip[2]);
            if k <= 0.0 { continue; }
            let c = shade(x, y);
            let rest = 1.0 - c[3] * k;
            for (d, c) in p.iter_mut().zip(c) { *d = (c * k * 255.0 + *d as f32 * rest + 0.5) as u8; }
        }
    }
    /// The pixels a shape can touch inside the clip: left, top, right, bottom.
    fn bounds(&self, points: impl Iterator<Item = P>, grow: f32) -> Option<(i32, i32, i32, i32)> {
        let c = self.clip();
        let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (x, y) in points { l = l.min(x); t = t.min(y); r = r.max(x); b = b.max(y); }
        let (l, t, r, b) = ((l - grow).max(c[0]).floor(), (t - grow).max(c[1]).floor(), (r + grow).min(c[2]).ceil(), (b + grow).min(c[3]).ceil());
        (l < r && t < b).then_some((l as i32, t as i32, r as i32, b as i32))
    }
    fn fill(&self, figures: &[Figure], winding: bool, brush: &ID2D1Brush) {
        let world = self.world();
        let lines: Vec<Vec<P>> = figures.iter().filter(|f| f.filled && f.line.len() > 2).map(|f| f.line.iter().map(|p| apply(&world, *p)).collect()).collect();
        let Some((l, t, r, b)) = self.bounds(lines.iter().flatten().copied(), 0.0) else { return };
        // Every edge, in each row of pixels it crosses.
        let mut rows: Vec<Vec<(P, P, i32)>> = vec![Vec::new(); (b - t) as usize];
        for line in &lines {
            for (i, &p) in line.iter().enumerate() {
                let q = line[(i + 1) % line.len()];
                if p.1 == q.1 { continue; }
                let (a, z, way) = if p.1 < q.1 { (p, q, 1) } else { (q, p, -1) };
                let (first, last) = ((a.1.floor() as i32).max(t), (z.1.ceil() as i32).min(b));
                for y in first..last { rows[(y - t) as usize].push((a, z, way)); }
            }
        }
        let shade = brush.shader(&world);
        let clip = self.clip();
        let mut s = self.0.surface.borrow_mut();
        let wide = (r - l) as usize;
        let (mut steps, mut cover, mut cuts) = (vec![0f32; wide + 2], vec![0f32; wide], Vec::<(f32, i32)>::new());
        for (i, edges) in rows.iter().enumerate() {
            if edges.is_empty() { continue; }
            let y = t + i as i32;
            // Straight sides all the way through this row: one look is exact.
            let looks = if edges.iter().all(|(a, z, _)| a.0 == z.0 && a.1 <= y as f32 && z.1 >= y as f32 + 1.0) { 1 } else { ROWS };
            steps.fill(0.0);
            for look in 0..looks {
                let sy = y as f32 + (look as f32 + 0.5) / looks as f32;
                cuts.clear();
                for (a, z, way) in edges { if a.1 <= sy && z.1 > sy { cuts.push((a.0 + (sy - a.1) * (z.0 - a.0) / (z.1 - a.1), *way)); } }
                cuts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                let mut turns = 0;
                for (x, way) in &cuts {
                    let before = if winding { turns != 0 } else { turns % 2 != 0 };
                    turns += if winding { *way } else { 1 };
                    let after = if winding { turns != 0 } else { turns % 2 != 0 };
                    if before == after { continue; }
                    // From here on every pixel is covered (or no longer), this one in part.
                    let x = (x - l as f32).clamp(0.0, wide as f32);
                    let (px, part) = (x as usize, x.fract());
                    let sign = if after { 1.0 } else { -1.0 } / looks as f32;
                    steps[px] += (1.0 - part) * sign;
                    steps[px + 1] += part * sign;
                }
            }
            let mut sum = 0.0;
            for (c, d) in cover.iter_mut().zip(&steps) { sum += d; *c = sum; }
            Self::blend(&mut s, &clip, y, l, &cover, &*shade);
        }
    }
    /// Lines `width` wide with round ends and corners: each pixel is as covered as its distance to the nearest line says.
    fn stroke(&self, figures: &[Figure], width: f32, brush: &ID2D1Brush) {
        let world = self.world();
        let half = width * grows(&world) / 2.0;
        let lines: Vec<(Vec<P>, bool)> = figures.iter().map(|f| (f.line.iter().map(|p| apply(&world, *p)).collect(), f.closed)).collect();
        let Some((l, t, r, b)) = self.bounds(lines.iter().flat_map(|(l, _)| l.iter().copied()), half + 1.0) else { return };
        let wide = (r - l) as usize;
        let mut cover = vec![0f32; wide * (b - t) as usize];
        for (line, closed) in &lines {
            let n = line.len();
            for i in 0..if *closed || n == 1 { n } else { n - 1 } {
                let (p, q) = (line[i], line[(i + 1) % n]);
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                let long = (dx * dx + dy * dy).max(1e-12);
                let g = half + 1.0;
                let (x0, x1) = (((p.0.min(q.0) - g).floor() as i32).max(l), ((p.0.max(q.0) + g).ceil() as i32).min(r));
                let (y0, y1) = (((p.1.min(q.1) - g).floor() as i32).max(t), ((p.1.max(q.1) + g).ceil() as i32).min(b));
                for y in y0..y1 {
                    let row = (y - t) as usize * wide;
                    for x in x0..x1 {
                        let (cx, cy) = (x as f32 + 0.5 - p.0, y as f32 + 0.5 - p.1);
                        let at = ((cx * dx + cy * dy) / long).clamp(0.0, 1.0);
                        let d = (cx - at * dx).hypot(cy - at * dy);
                        let c = ((d + half).min(0.5) - (d - half).max(-0.5)).clamp(0.0, 1.0);
                        let slot = &mut cover[row + (x - l) as usize];
                        if c > *slot { *slot = c; }
                    }
                }
            }
        }
        let shade = brush.shader(&world);
        let clip = self.clip();
        let mut s = self.0.surface.borrow_mut();
        for (i, row) in cover.chunks_exact(wide).enumerate() { Self::blend(&mut s, &clip, t + i as i32, l, row, &*shade); }
    }
    fn ellipse(e: &D2D1_ELLIPSE) -> Figure { Figure { line: around(e.radiusX, e.radiusY, 0.0, std::f32::consts::TAU).map(|(x, y)| (e.point.x + x, e.point.y + y)).collect(), filled: true, closed: true } }
    fn rounded(r: &D2D1_ROUNDED_RECT) -> Figure {
        let b = r.rect;
        let (rx, ry) = (r.radiusX.clamp(0.0, (b.right - b.left).max(0.0) / 2.0), r.radiusY.clamp(0.0, (b.bottom - b.top).max(0.0) / 2.0));
        let mut line = Vec::new();
        for (x, y, turn) in [(b.right - rx, b.bottom - ry, 0.0f32), (b.left + rx, b.bottom - ry, 1.0), (b.left + rx, b.top + ry, 2.0), (b.right - rx, b.top + ry, 3.0)] {
            let a = turn * std::f32::consts::FRAC_PI_2;
            line.push((x + rx * a.cos(), y + ry * a.sin()));
            if rx > 0.0 && ry > 0.0 { line.extend(around(rx, ry, a, std::f32::consts::FRAC_PI_2).map(|(dx, dy)| (x + dx, y + dy))); }
        }
        Figure { line, filled: true, closed: true }
    }
    pub fn FillGeometry(&self, g: &ID2D1PathGeometry, b: &ID2D1Brush, _: Option<()>) { let p = g.0.borrow(); self.fill(&p.figures, p.winding, b); }
    pub fn DrawGeometry(&self, g: &ID2D1PathGeometry, b: &ID2D1Brush, width: f32, _: impl StrokeStyle) { self.stroke(&g.0.borrow().figures, width, b); }
    pub fn FillRectangle(&self, r: &D2D_RECT_F, b: &ID2D1Brush) { self.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: *r, radiusX: 0.0, radiusY: 0.0 }, b); }
    pub fn FillRoundedRectangle(&self, r: &D2D1_ROUNDED_RECT, b: &ID2D1Brush) { self.fill(&[Self::rounded(r)], true, b); }
    pub fn DrawRoundedRectangle(&self, r: &D2D1_ROUNDED_RECT, b: &ID2D1Brush, width: f32, _: impl StrokeStyle) { self.stroke(&[Self::rounded(r)], width, b); }
    pub fn FillEllipse(&self, e: &D2D1_ELLIPSE, b: &ID2D1Brush) { self.fill(&[Self::ellipse(e)], true, b); }
    pub fn DrawEllipse(&self, e: &D2D1_ELLIPSE, b: &ID2D1Brush, width: f32, _: impl StrokeStyle) { self.stroke(&[Self::ellipse(e)], width, b); }
    pub fn DrawLine(&self, p: D2D_POINT_2F, q: D2D_POINT_2F, b: &ID2D1Brush, width: f32, _: impl StrokeStyle) { self.stroke(&[Figure { line: vec![(p.x, p.y), (q.x, q.y)], ..Default::default() }], width, b); }
    /// Words: drawn by the system's text engine into a picture of their own, then laid on as any other shape.
    pub fn DrawTextLayout(&self, at: D2D_POINT_2F, layout: &IDWriteTextLayout, brush: &ID2D1Brush, _: D2D1_DRAW_TEXT_OPTIONS) {
        let Paint::Flat(colour) = brush.0.paint else { return };
        let world = self.world();
        let k = grows(&world);
        let (x, y) = apply(&world, (at.x, at.y));
        // A letter may reach a little out of its line's box.
        let (w, h) = layout.size();
        let edge = 4.0 * k;
        let Some((l, t, r, b)) = self.bounds([(x, y), (x + w * k, y + h * k)].into_iter(), edge) else { return };
        let mut words = Words { w: r - l, h: b - t, bgra: vec![0; ((r - l) * (b - t) * 4) as usize] };
        layout.draw(&mut words, k, x - l as f32, y - t as f32, [colour.r, colour.g, colour.b]);
        let a = (colour.a * brush.0.opacity.get()).clamp(0.0, 1.0);
        let shade = |x: i32, y: i32| { let at = (((y - t) * words.w + x - l) * 4) as usize; std::array::from_fn(|c| words.bgra[at + c] as f32 / 255.0 * a) };
        let clip = self.clip();
        let full = vec![1.0; words.w as usize];
        let mut s = self.0.surface.borrow_mut();
        for y in t..b { Self::blend(&mut s, &clip, y, l, &full, &shade); }
    }
    /// Direct2D draws into a window's bitmap here; the picture is this target's own (resize).
    pub fn BindDC(&self, _: (), r: &RECT) -> Result<()> { self.resize((r.right - r.left, r.bottom - r.top)); Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn target(w: i32, h: i32) -> ID2D1DCRenderTarget { let t = ID2D1Factory.CreateDCRenderTarget(&Default::default()).unwrap(); t.resize((w, h)); t.BeginDraw(); t }
    fn alpha(t: &ID2D1DCRenderTarget) -> Vec<u8> { let (w, h) = t.size(); t.copy((0, 0, w, h)).chunks_exact(4).map(|p| p[3]).collect() }
    fn area(t: &ID2D1DCRenderTarget) -> f32 { alpha(t).iter().map(|a| *a as f32 / 255.0).sum() }
    const WHITE: D2D1_COLOR_F = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    fn r(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F { D2D_RECT_F { left, top, right, bottom } }
    #[test]
    fn shapes_cover_their_own_area() {
        let t = target(100, 100);
        let b = t.CreateSolidColorBrush(&WHITE, None).unwrap();
        t.FillRectangle(&r(10.25, 20.5, 30.75, 40.0), &b);
        assert!((area(&t) - 20.5 * 19.5).abs() < 0.6, "{}", area(&t));
        t.Clear(None);
        t.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: 50.0, y: 50.0 }, radiusX: 20.0, radiusY: 20.0 }, &b);
        assert!((area(&t) - std::f32::consts::PI * 400.0).abs() < 4.0, "{}", area(&t));
        t.Clear(None);
        // A line 4 wide and 30 long with its two round ends.
        t.DrawLine(D2D_POINT_2F { x: 20.0, y: 50.0 }, D2D_POINT_2F { x: 50.0, y: 50.0 }, &b, 4.0, None);
        assert!((area(&t) - (120.0 + std::f32::consts::PI * 4.0)).abs() < 2.0, "{}", area(&t));
    }
    #[test]
    fn clips_nest_and_a_transform_moves_and_scales() {
        let t = target(40, 40);
        let b = t.CreateSolidColorBrush(&WHITE, None).unwrap();
        t.SetDpi(192.0, 192.0);
        t.PushAxisAlignedClip(&r(0.0, 0.0, 10.0, 20.0), D2D1_ANTIALIAS_MODE_ALIASED);
        t.PushAxisAlignedClip(&r(5.0, 0.0, 20.0, 5.0), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        t.FillRectangle(&r(0.0, 0.0, 20.0, 20.0), &b);
        assert_eq!(area(&t), 100.0, "10..20 by 0..10 pixels");
        t.PopAxisAlignedClip(); t.PopAxisAlignedClip();
        t.Clear(None);
        t.SetTransform(&Matrix3x2 { M11: 2.0, M22: 2.0, M31: 4.0, ..Default::default() });
        t.FillRectangle(&r(0.0, 0.0, 1.0, 1.0), &b);
        let a = alpha(&t);
        assert!(area(&t) == 16.0 && a[8] == 255 && a[11] == 255 && a[7] == 0 && a[12] == 0);
    }
    #[test]
    fn an_arc_goes_the_way_it_is_told() {
        let t = target(60, 60);
        let b = t.CreateSolidColorBrush(&WHITE, None).unwrap();
        // Three quarters of a disc of 20 around (30, 30), clockwise from its top.
        let g = ID2D1Factory.CreatePathGeometry().unwrap();
        let s = g.Open().unwrap();
        s.BeginFigure(D2D_POINT_2F { x: 30.0, y: 30.0 }, D2D1_FIGURE_BEGIN_FILLED);
        s.AddLine(D2D_POINT_2F { x: 30.0, y: 10.0 });
        s.AddArc(&D2D1_ARC_SEGMENT { point: D2D_POINT_2F { x: 10.0, y: 30.0 }, size: D2D_SIZE_F { width: 20.0, height: 20.0 }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_LARGE });
        s.EndFigure(D2D1_FIGURE_END_CLOSED);
        t.FillGeometry(&g, &b, None);
        assert!((area(&t) - std::f32::consts::PI * 300.0).abs() < 4.0, "{}", area(&t));
        let a = alpha(&t);
        assert!(a[20 * 60 + 20] == 0 && a[20 * 60 + 40] == 255 && a[40 * 60 + 20] == 255, "the top left quarter is left out");
    }
}
