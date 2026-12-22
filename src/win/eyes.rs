//! The mascot's eyes: two white shapes and no mouth, so every expression is in their size, their lids and where the
//! (unseen) head they sit on is turned. They never follow the pointer; small glances of their own keep them alive.
//! Springs, lids and gaze follow visi (MIT, see THIRD-PARTY-NOTICES.md); the eyes' shape and the numbers below are Sora's.
//! Units: the mascot's 160 x 70 face, from its middle, y down. Study: docs/RISET-MASKOT-VISI.md.

use std::f32::consts::{PI, TAU};
use super::{lerp, smooth};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Feeling { Neutral, Warm, Curious, Delighted, Startled }

const WIDE: usize = 0;
const TALL: usize = 1;
const SIZE: usize = 2;
/// The right eye grows by this share, the left one shrinks by 0.4 of it.
const UNEVEN: usize = 3;
/// Where the lower lid is (2 out of the way, 0 the eye's middle), and how round the eye's top is.
const LID: usize = 4;
const ROUND: usize = 5;
const NOD: usize = 6;
const ROLL: usize = 7;
const BOUNCE: usize = 8;
const N: usize = 9;

impl Feeling {
    fn pose(self) -> [f32; N] {
        match self {
            //                   wide  tall  size  uneven lid  round nod   roll  bounce
            Self::Neutral   => [1.00, 1.00, 1.00, 0.00, 2.00, 0.00, 0.00, 0.00, 0.0],
            Self::Warm      => [1.08, 0.98, 1.06, 0.00, 0.35, 0.80, 0.02, 0.03, 0.0],
            Self::Curious   => [1.02, 1.04, 1.00, 0.20, 2.00, 0.00, 0.03, 0.13, 0.0],
            Self::Delighted => [1.14, 1.04, 1.16, 0.00, 0.00, 1.00, 0.00, 0.00, 1.0],
            Self::Startled  => [1.02, 1.12, 1.10, 0.00, 2.00, 0.25, -0.03, 0.00, 0.0],
        }
    }
    /// How long the change takes (s) and the kick that goes with it.
    fn arrive(self) -> (f32, f32) {
        match self { Self::Neutral => (0.7, 0.0), Self::Warm => (0.55, -0.5), Self::Curious => (0.6, 0.5), Self::Delighted => (0.4, 1.0), Self::Startled => (0.25, 1.4) }
    }
}

#[derive(Clone, Copy, Default, Debug)]
struct Sprung { x: f32, v: f32 }
impl Sprung {
    /// An implicit step: these springs are too fast for a plain one at a slow frame.
    fn step(&mut self, to: f32, w: f32, damping: f32, dt: f32) { self.v = (self.v + w * w * (to - self.x) * dt) / (1.0 + 2.0 * damping * w * dt); self.x += self.v * dt; }
}

/// One eye before the feeling is laid on it: its box, how flat its top is (sleepy, 0..1), how open a blink leaves it
/// (1 open) and how small it is drawn (behind the film glasses).
#[derive(Clone, Copy)]
pub struct Eye { pub w: f32, pub h: f32, pub flat: f32, pub lid: f32, pub shrink: f32 }

pub struct Eyes {
    pub feeling: Feeling, pose: [Sprung; N], pop: Sprung, clock: f32,
    /// The glance: where it looks now (if it does), when that changes, and the gaze and head on their way there.
    look: Option<(f32, f32)>, look_next: f32, focus: [f32; 2], head: [Sprung; 2], gaze: [Sprung; 2],
}
/// Half of the gap between the eyes' middles.
pub const APART: f32 = 23.0;
const CORNER: f32 = 9.0;
/// The head under them: half its width and height. Turned, the far eye narrows.
const HEAD: (f32, f32) = (46.0, 44.0);

impl Eyes {
    pub fn new() -> Self {
        Self { feeling: Feeling::Neutral, pose: Feeling::Neutral.pose().map(|x| Sprung { x, v: 0.0 }), pop: Sprung::default(), clock: 0.0, look: None, look_next: 2.0, focus: [0.0; 2], head: Default::default(), gaze: Default::default() }
    }
    pub fn feel(&mut self, to: Feeling) {
        if to == self.feeling { return; }
        self.feeling = to;
        self.pop.v += 9.0 * to.arrive().1;
    }
    /// `glance`: how far it may look around by itself (1 at rest, 0 while something else moves the face).
    pub fn step(&mut self, dt: f32, glance: f32) {
        self.clock += dt;
        if glance <= 0.0 { self.look = None; self.look_next = self.look_next.max(self.clock + 1.0); }
        else if self.clock >= self.look_next {
            let r = super::rand;
            (self.look, self.look_next) = match self.look {
                Some(_) => (None, self.clock + 2.0 + 3.0 * r()),
                None => (Some((if r() < 0.5 { -1.0 } else { 1.0 } * glance * lerp(0.18, 0.4, r()), glance * lerp(-0.1, 0.15, r()))), self.clock + 0.6 + r()),
            };
        }
        let to = self.look.map_or([0.0; 2], |(x, y)| [x, y]);
        let (target, w) = (self.feeling.pose(), 4.74 / self.feeling.arrive().0);
        let n = (dt * 240.0).ceil().max(1.0);
        let dt = dt / n;
        for _ in 0..n as usize {
            // Eyes settle without overshoot, and sooner than the head, which goes a little past.
            for i in 0..N { if matches!(i, NOD | ROLL) { self.pose[i].step(target[i], w * 1.15, 0.7, dt) } else { self.pose[i].step(target[i], w * 1.5, 1.0, dt) } }
            self.pop.step(0.0, TAU * 3.1, 0.3, dt);
            // A glance: the eyes go first, the head follows and takes them back to its middle.
            for k in 0..2 {
                self.focus[k] = to[k] + (self.focus[k] - to[k]) * (-dt * 40.0).exp();
                self.head[k].step(self.focus[k], TAU * 2.8, 0.9, dt);
                self.gaze[k].step(((self.focus[k] - self.head[k].x) * 2.2).clamp(-1.0, 1.0), TAU * 5.8, 0.95, dt);
            }
        }
    }
    /// Something is on its way: worth drawing at the full rate.
    pub fn moving(&self) -> bool { self.pose.iter().chain(&self.head).chain(&self.gaze).chain([&self.pop]).any(|s| s.v.abs() > 0.06) || self.pose[BOUNCE].x > 0.02 }
    fn hop(&self) -> f32 { self.pose[BOUNCE].x * (self.clock * 5.2).sin().abs() }
    /// A point of the resting face, laid on the head and turned with it.
    fn place(&self, x: f32, y: f32) -> (f32, f32) {
        let v = (y.abs() / HEAD.1).min(1.0);
        let w = HEAD.0 * (1.0 - v.powf(3.2)).powf(1.0 / 3.2);
        let z = 1.1 * (w * w - x * x).max(0.0).sqrt();
        let (sr, cr) = self.pose[ROLL].x.sin_cos();
        let (sy, cy) = (self.head[0].x * 38.0 * PI / 180.0).sin_cos();
        let (sp, cp) = (self.pose[NOD].x - self.head[1].x * 0.4).sin_cos();
        let (x, y) = (cr * x - sr * y, cr * y + sr * x);
        let (x, z) = (cy * x + sy * z, cy * z - sy * x);
        (x, cp * y + sp * z - 2.6 * self.hop())
    }
    /// The middle of an eye on the resting face, for what is drawn in its place (side -1 left, 1 right).
    fn middle(&self, side: f32) -> (f32, f32) { (side * APART + self.gaze[0].x * 5.0, -self.gaze[1].x * 4.0) }
    pub fn centre(&self, side: f32) -> (f32, f32) { let (x, y) = self.middle(side); self.place(x, y) }
    /// One eye's outline: a rounded box whose top rounds or flattens, cut by the lower lid. Found by walking out from its middle.
    pub fn outline(&self, side: f32, eye: Eye) -> Vec<(f32, f32)> {
        let p = |i: usize| self.pose[i].x;
        let lid = eye.lid.clamp(0.0, 1.0);
        let size = p(SIZE) * (1.0 + p(UNEVEN) * if side > 0.0 { 1.0 } else { -0.4 }) * eye.shrink;
        let (w, h) = (eye.w / 2.0 * size, eye.h / 2.0 * size);
        // A blink closes to a short dash, a little wider than the open eye.
        let (hw, hh) = (lerp(w * 1.1, w * p(WIDE), lid), lerp(h.min(3.0 * eye.shrink), h * p(TALL), lid));
        let limit = (hw.min(hh) - 0.05).max(0.3);
        let bottom = (CORNER * size).min(limit);
        let top = lerp(lerp(CORNER * size, hw, p(ROUND).clamp(0.0, 1.0)), 2.2, smooth(eye.flat)).min(limit);
        let rise = h / 1.22;
        let cut = rise * (2.0 + (p(LID) - 2.0) * smooth((lid - 0.2) / 0.6));
        let inside = |x: f32, y: f32| {
            let r = if y < 0.0 { top } else { bottom };
            let (qx, qy) = (x.abs() - hw + r, y.abs() - hh + r);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            // The lid's corners are rounded too.
            let (l, k) = (y - cut, 0.25 * w.min(rise));
            let t = (0.5 + 0.5 * (d - l) / k).clamp(0.0, 1.0);
            lerp(l, d, t) + k * t * (1.0 - t) < 0.0
        };
        let from = (cut.min(hh) - hh) / 2.0;
        // The squash of a change goes to the eyes: there is no head to see it on.
        let stretch = (0.16 * self.pop.x + 0.05 * self.hop()).exp();
        // Cut from below they would sit high: most of that is taken back.
        let (cx, cy) = self.middle(side);
        let cy = cy - 0.7 * from;
        (0..96).map(|i| {
            let (uy, ux) = (i as f32 / 96.0 * TAU).sin_cos();
            let (mut a, mut b) = (0.0, 2.0 * w.max(h) + hw);
            for _ in 0..13 { let m = (a + b) / 2.0; if inside(ux * m, from + uy * m) { a = m } else { b = m } }
            self.place(cx + ux * a / stretch.sqrt(), cy + (from + uy * a) * stretch)
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const OPEN: Eye = Eye { w: 22.0, h: 37.0, flat: 0.0, lid: 1.0, shrink: 1.0 };
    const ALL: [Feeling; 5] = [Feeling::Neutral, Feeling::Warm, Feeling::Curious, Feeling::Delighted, Feeling::Startled];
    fn span(line: &[(f32, f32)]) -> (f32, f32, f32, f32) { line.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |(l, t, r, b), p| (l.min(p.0), t.min(p.1), r.max(p.0), b.max(p.1))) }
    #[test]
    fn at_rest_they_are_soras_own_eyes() {
        let (l, t, r, b) = span(&Eyes::new().outline(-1.0, OPEN));
        assert!((r - l - 22.0).abs() < 0.2 && (b - t - 37.0).abs() < 0.2 && ((l + r) / 2.0 + APART).abs() < 0.1, "{l} {t} {r} {b}");
    }
    #[test]
    fn every_feeling_stays_in_the_notch_and_apart_from_any_other() {
        for from in ALL { for to in ALL {
            let mut e = Eyes::new();
            e.feel(from); for _ in 0..60 { e.step(1.0 / 60.0, 1.0); }
            e.feel(to);
            for i in 0..240 {
                e.step(if i % 40 == 0 { 0.034 } else { 1.0 / 60.0 }, 1.0);
                let (a, b) = (span(&e.outline(-1.0, OPEN)), span(&e.outline(1.0, OPEN)));
                for (l, t, r, b) in [a, b] { assert!(l > -70.0 && r < 70.0 && t > -31.5 && b < 31.5, "{from:?} to {to:?} step {i}: {l} {t} {r} {b}"); }
                assert!(b.0 - a.2 > 3.0, "{from:?} to {to:?} step {i}: the eyes touch");
            }
        } }
    }
    #[test]
    fn they_glance_by_themselves_then_look_ahead_again_and_hold_still_when_told() {
        let mut e = Eyes::new();
        let (mut far, mut back) = (0.0f32, 0);
        for _ in 0..60 * 60 { e.step(1.0 / 60.0, 1.0); let x = e.head[0].x.abs(); far = far.max(x); back += (x < 0.01) as u32; }
        assert!(far > 0.18 && far < 0.45 && back > 900, "{far} {back}");
        for _ in 0..120 { e.step(1.0 / 60.0, 0.0); }
        for _ in 0..1200 { e.step(1.0 / 60.0, 0.0); assert!(e.head[0].x.abs() < 0.01 && !e.moving()); }
    }
    #[test]
    fn a_blink_is_a_dash_and_happy_eyes_lose_their_lower_half() {
        let mut e = Eyes::new();
        let (l, t, r, b) = span(&e.outline(1.0, Eye { lid: 0.0, ..OPEN }));
        assert!(r - l > 22.0 && b - t < 6.5);
        e.feel(Feeling::Delighted);
        for _ in 0..120 { e.step(1.0 / 60.0, 0.0); }
        let (_, t, _, b) = span(&e.outline(1.0, OPEN));
        // Near the middle, give or take the bounce.
        assert!(b - t < 26.0 && (t + b).abs() < 14.0, "{t} {b}");
    }
}
