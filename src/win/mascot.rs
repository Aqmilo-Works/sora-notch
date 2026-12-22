//! The mascot: a head with two white eyes and no mouth. Every expression is in the eyes' size, their lids and where the
//! head turns. It never follows the pointer; small glances of its own keep it alive. This file moves it and gives what
//! to draw as plain shapes (mascot_draw.rs draws them); mood.rs decides how it feels, senses.rs sees what goes on.
//! Springs, lids, gaze, gestures and the spikes of anger follow visi (MIT, see THIRD-PARTY-NOTICES.md), tuned for Sora.
//! Units: visi's, y up, the resting head's middle at 0; UNIT turns them into notch px. Study: docs/RISET-MASKOT-VISI.md.
use std::f64::consts::{PI, TAU};
use super::{mood::{Dice, Event, Feeling, Mood, FEELINGS}, senses::{Sky, World}};

pub type P = (f64, f64);
pub type Rgb = [f64; 3];
/// Notch px in one unit: the resting head is 47 of the notch's 64 px tall, so that it still fits at the top of a bounce.
pub const UNIT: f64 = 236.0;
/// One beat of the music, and one round of reactions to a film.
const BEAT: f64 = 0.54;
const FILM: f64 = 90.0;
/// Someone back at the PC for BACK seconds wakes a sleeper. A click does so at once, and keeps it awake for DOZE.
const BACK: f64 = 20.0;
const DOZE: f64 = 25.0;
const SEAT: f64 = -101.0;
/// How hard a click sets it wobbling (radians a second): about 6 degrees at first, still within a second.
const WOBBLE: f64 = 2.4;
/// How long (s) the dancing stops after a click on it.
const HUSH: f64 = 2.0;

// ---------------------------------------------------------------- small maths
#[derive(Clone, Copy, Default, Debug)]
struct Sprung { x: f64, v: f64 }
impl Sprung {
    fn at(x: f64) -> Self { Self { x, v: 0.0 } }
    /// One implicit step: it stays steady when the spring is fast.
    fn step(&mut self, to: f64, w: f64, damping: f64, dt: f64) { self.v = (self.v + w * w * (to - self.x) * dt) / (1.0 + 2.0 * damping * w * dt); self.x += self.v * dt; }
}
fn smooth(t: f64) -> f64 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn approach(from: f64, to: f64, dt: f64, rate: f64) -> f64 { to + (from - to) * (-dt * rate).exp() }
/// Free up to `from`, then softer, never past `most`.
fn held(v: f64, from: f64, most: f64) -> f64 { let s = v.abs(); if s <= from { v } else { v.signum() * (from + (most - from) * ((s - from) / (most - from)).tanh()) } }
/// Straight lines between (time, value) points; holds the last value.
fn keys(t: f64, k: &[P]) -> f64 {
    if t <= k[0].0 { return k[0].1; }
    for w in k.windows(2) { if t <= w[1].0 { return w[0].1 + (w[1].1 - w[0].1) * (t - w[0].0) / (w[1].0 - w[0].0); } }
    k[k.len() - 1].1
}
/// A polygon with each corner (x, y, radius) rounded.
fn soft(corners: &[(f64, f64, f64)]) -> Vec<P> {
    let n = corners.len();
    let mut out = Vec::with_capacity(n * 7);
    for i in 0..n {
        let (x, y, r) = corners[i];
        let to = |(a, b, _): (f64, f64, f64)| { let d = (a - x).hypot(b - y).max(1e-9); let k = r.min(d / 2.0) / d; (x + (a - x) * k, y + (b - y) * k) };
        let ((a, b), (c, d)) = (to(corners[(i + n - 1) % n]), to(corners[(i + 1) % n]));
        for s in 0..7 { let t = s as f64 / 6.0; let u = 1.0 - t; out.push((u * u * a + 2.0 * u * t * x + t * t * c, u * u * b + 2.0 * u * t * y + t * t * d)); }
    }
    out
}
fn mirror(corners: &[(f64, f64, f64)]) -> Vec<(f64, f64, f64)> { corners.iter().rev().map(|&(x, y, r)| (-x, y, r)).collect() }
fn both(half: &[(f64, f64, f64)]) -> Vec<(f64, f64, f64)> { let mut l = half.to_vec(); l.extend(mirror(half)); l }
/// The part of a convex shape where side(point) is above 0.
fn cut(line: &[P], side: impl Fn(P) -> f64) -> Vec<P> {
    let mut out = Vec::new();
    for (i, &p) in line.iter().enumerate() {
        let q = line[(i + 1) % line.len()];
        let (a, b) = (side(p), side(q));
        if a > 0.0 { out.push(p); }
        if (a > 0.0) != (b > 0.0) { let t = a / (a - b); out.push((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)); }
    }
    out
}
fn round(x: f64, y: f64, r: f64, n: usize) -> Vec<P> { (0..n).map(|i| { let (s, c) = (i as f64 / n as f64 * TAU).sin_cos(); (x + r * c, y + r * s) }).collect() }
/// A box with rounded corners, from its left top.
fn block(x: f64, y: f64, w: f64, h: f64, r: f64) -> Vec<P> { soft(&[(x, y, r * 1.6), (x + w, y, r * 1.6), (x + w, y + h, r * 1.6), (x, y + h, r * 1.6)]) }

// ---------------------------------------------------------------- what it is made of
/// Half width and half height of the head and how square it is, then an eye's middle, half width, half height and corner.
#[derive(Clone, Copy)]
struct Head { wide: f64, half: f64, n: f64, x: f64, y: f64, w: f64, h: f64, corner: f64 }
const SQUARE: Head = Head { wide: 0.125, half: 0.1, n: 3.4, x: 0.0525, y: 0.004, w: 0.0251, h: 0.0422, corner: 0.0205 };
/// A circle leaves less room beside the eyes: they sit closer and are a little smaller.
const CIRCLE: Head = Head { wide: 0.104, half: 0.104, n: 2.0, x: 0.0435, y: 0.004, w: 0.0226, h: 0.038, corner: 0.0185 };

const EYE_WIDE: usize = 0;
const EYE_TALL: usize = 1;
const EYE_SIZE: usize = 2;
/// The right eye grows by this share, the left one shrinks by 0.4 of it.
const UNEVEN: usize = 3;
/// The lids: 2 out of the way, 0 at the eye's middle; LID_LEAN tilts the upper one.
const LID_TOP: usize = 4;
const LID_LEAN: usize = 5;
const LID_LOW: usize = 6;
/// How far the eye's top corners round off.
const ROUND: usize = 7;
const LOOK_Y: usize = 8;
const HEAD_WIDE: usize = 9;
const HEAD_TALL: usize = 10;
const RISE: usize = 11;
const BOW: usize = 12;
const LIE: usize = 13;
const NEAR: usize = 14;
const BOUNCE: usize = 15;
const DART: usize = 16;
const TREMBLE: usize = 17;
/// The kick a feeling arrives with.
const POP: usize = 18;
const POSE: usize = 19;
const POSES: [[f64; POSE]; FEELINGS] = [
    //               wide tall  size  uneven top  lean low  round look  hwide htall rise bow  lie  near bounce dart tremble pop
    /* neutral    */ [1.0, 1.0, 1.0, 0.0, 2.0, 0.0, 2.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    /* warm       */ [1.1, 1.0, 1.06, 0.0, 2.0, 0.0, 0.35, 0.8, 0.0, 1.04, 0.98, 0.0, 0.03, 0.06, 0.02, 0.0, 0.0, 0.0, -0.5],
    /* unsure     */ [1.0, 0.96, 1.0, 0.1, 0.75, -0.3, 2.0, 0.0, 0.0, 0.97, 0.97, -0.01, 0.03, -0.09, -0.02, 0.0, 1.0, 0.0, -0.3],
    /* delighted  */ [1.14, 1.04, 1.14, 0.0, 2.0, 0.0, 0.0, 1.0, 0.0, 1.07, 1.02, 0.012, -0.03, 0.0, 0.05, 1.0, 0.0, 0.0, 1.0],
    /* angry      */ [1.1, 1.02, 1.12, 0.0, 0.42, 0.42, 2.0, 0.0, 0.0, 1.1, 0.93, -0.012, 0.09, 0.0, 0.05, 0.0, 0.0, 0.5, -1.0],
    /* deflated   */ [1.06, 0.86, 0.98, 0.0, 0.4, -0.36, 2.0, 0.0, -0.9, 1.0, 0.92, -0.03, 0.16, 0.1, -0.04, 0.0, 0.0, 0.0, -0.8],
    /* disdainful */ [1.1, 1.0, 1.02, 0.0, 0.15, 0.0, 2.0, 0.0, -0.3, 1.0, 1.02, 0.008, -0.1, 0.0, -0.02, 0.0, 0.0, 0.0, 0.3],
];
/// Pleasure, arousal and dominance: how far apart two feelings are, and how large and fast it moves in one.
const PAD: [[f64; 3]; FEELINGS] = [[0.0, 0.0, 0.0], [0.5, 0.0, 0.25], [-0.25, 0.25, -0.5], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0], [-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0]];

const NOD: usize = 0;
const LIFT: usize = 1;
const ROLL: usize = 2;
const TURN: usize = 3;
const GAZE_X: usize = 4;
const GAZE_Y: usize = 5;
const WIDE: usize = 6;
const LEAN: usize = 7;
const SQUINT: usize = 8;
const PARTS: usize = 9;
/// How far a full move goes, and which lag it has (0 eyes, 1 head, 2 body).
const FULL: [f64; PARTS] = [0.065, 0.01, 0.05, 0.3, 1.0, 1.0, 1.0, 0.012, 1.0];
const LAG: [usize; PARTS] = [1, 1, 1, 1, 0, 0, 0, 2, 1];
/// lag: frames before the eyes, the head and the body start (24 a second). moves: (part, [(frame, place, speed in Hz, damping)]).
struct Gesture { name: &'static str, lag: [f64; 3], at: f64, way: f64, beat: f64, blink: f64, turns: bool, moves: &'static [(usize, &'static [(f64, f64, f64, f64)])] }
const GESTURES: [Gesture; 12] = [
    Gesture { name: "up-nod", lag: [0.0, 2.0, 4.0], at: 4.0, way: -1.0, beat: 8.5, blink: 0.0, turns: false, moves: &[(GAZE_Y, &[(0.0, 0.5, 4.5, 1.0), (11.0, 0.0, 4.5, 1.0)]), (NOD, &[(0.0, 0.35, 3.0, 1.0), (4.0, -1.0, 4.5, 1.0), (8.5, 0.0, 2.6, 1.0)]), (LIFT, &[(0.0, -0.3, 3.0, 1.0), (4.0, 1.0, 4.5, 1.0), (8.5, 0.0, 2.6, 1.0)]), (ROLL, &[(4.0, 0.35, 4.5, 1.0), (8.5, 0.0, 2.6, 1.0)])] },
    Gesture { name: "hard-nod", lag: [0.0, 2.0, 3.0], at: 4.0, way: 1.0, beat: 8.0, blink: 0.5, turns: false, moves: &[(GAZE_Y, &[(0.0, -0.5, 4.5, 1.0), (10.0, 0.0, 4.5, 1.0)]), (NOD, &[(0.0, -0.15, 3.0, 1.0), (4.0, 1.0, 3.4, 0.5), (9.0, 0.0, 3.0, 1.0)]), (LIFT, &[(0.0, 0.15, 3.0, 1.0), (4.0, -0.8, 3.4, 0.5), (9.0, 0.0, 3.0, 1.0)])] },
    Gesture { name: "soft-nod", lag: [0.0, 3.0, 5.0], at: 4.0, way: 1.0, beat: 9.15, blink: 0.0, turns: true, moves: &[(GAZE_Y, &[(0.0, -0.3, 3.0, 1.0), (12.0, 0.0, 1.5, 1.0)]), (NOD, &[(0.0, -0.1, 2.5, 1.0), (4.0, 0.7, 3.2, 1.0), (9.1, 0.0, 2.5, 1.0)]), (LIFT, &[(0.0, 0.1, 2.5, 1.0), (4.0, -0.5, 3.2, 1.0), (9.1, 0.0, 2.5, 1.0)]), (ROLL, &[(4.0, 0.4, 3.2, 1.0), (9.1, 0.0, 2.5, 1.0)]), (TURN, &[(4.0, 0.25, 3.2, 1.0), (9.1, 0.0, 2.5, 1.0)])] },
    Gesture { name: "small-beat", lag: [0.0, 1.5, 3.0], at: 0.0, way: 1.0, beat: 3.0, blink: 0.0, turns: false, moves: &[(NOD, &[(0.0, 0.4, 5.0, 1.0), (3.0, 0.0, 3.6, 1.0)]), (LIFT, &[(0.0, -0.3, 5.0, 1.0), (3.0, 0.0, 3.6, 1.0)]), (TURN, &[(0.0, 0.3, 5.0, 1.0), (3.0, 0.0, 3.6, 1.0)])] },
    Gesture { name: "eye-lead", lag: [0.0, 3.0, 5.0], at: 0.0, way: 1.0, beat: 4.5, blink: 0.0, turns: false, moves: &[(GAZE_Y, &[(0.0, -1.0, 4.5, 1.0), (9.0, 0.0, 3.0, 1.0)]), (GAZE_X, &[(0.0, 0.5, 4.5, 1.0), (9.0, 0.0, 3.0, 1.0)]), (TURN, &[(0.0, 0.45, 4.5, 1.0), (4.5, 0.0, 2.6, 1.0)]), (NOD, &[(0.0, 0.7, 4.5, 1.0), (4.5, 0.0, 2.6, 1.0)]), (LIFT, &[(0.0, -0.5, 4.5, 1.0), (4.5, 0.0, 2.6, 1.0)])] },
    Gesture { name: "body-lift", lag: [2.0, 4.0, 0.0], at: 0.0, way: -1.0, beat: 5.0, blink: 0.0, turns: false, moves: &[(LEAN, &[(0.0, 1.0, 4.5, 1.0), (9.0, 0.0, 2.2, 1.0)]), (GAZE_Y, &[(0.0, 0.4, 4.5, 1.0), (7.0, 0.0, 4.5, 1.0)]), (NOD, &[(0.0, -0.6, 4.5, 1.0), (5.0, 0.0, 2.2, 1.0)]), (LIFT, &[(0.0, 0.8, 4.5, 1.0), (5.0, 0.0, 2.2, 1.0)])] },
    Gesture { name: "take", lag: [0.0, 2.0, 4.0], at: 4.0, way: -1.0, beat: 8.0, blink: 0.6, turns: false, moves: &[(GAZE_Y, &[(0.0, -0.5, 4.5, 1.0), (5.0, 0.4, 4.5, 1.0), (10.0, 0.0, 4.5, 1.0)]), (WIDE, &[(7.0, 1.0, 8.0, 1.0), (11.0, 0.0, 2.5, 1.0)]), (NOD, &[(0.0, 0.8, 4.5, 1.0), (4.0, -1.0, 8.0, 1.0), (8.0, 0.0, 2.0, 1.0)]), (LIFT, &[(0.0, -0.7, 4.5, 1.0), (4.0, 1.2, 8.0, 1.0), (8.0, 0.0, 2.0, 1.0)])] },
    Gesture { name: "shake", lag: [0.0, 0.0, 2.0], at: 0.0, way: 0.0, beat: 2.5, blink: 0.0, turns: false, moves: &[(TURN, &[(0.0, 0.7, 6.0, 1.0), (2.5, -0.7, 6.0, 1.0), (5.5, 0.4, 6.0, 1.0), (8.5, 0.0, 3.0, 1.0)]), (GAZE_X, &[(0.0, -0.25, 6.0, 1.0), (2.5, 0.25, 6.0, 1.0), (5.5, -0.15, 6.0, 1.0), (8.5, 0.0, 3.0, 1.0)])] },
    Gesture { name: "tilt", lag: [0.0, 1.0, 3.0], at: 0.0, way: 0.0, beat: 6.0, blink: 0.0, turns: false, moves: &[(ROLL, &[(0.0, 1.0, 3.0, 1.0), (14.0, 0.0, 1.6, 1.0)]), (LIFT, &[(0.0, 0.3, 3.0, 1.0), (14.0, 0.0, 1.6, 1.0)]), (GAZE_Y, &[(0.0, 0.2, 4.5, 1.0), (12.0, 0.0, 4.5, 1.0)])] },
    Gesture { name: "look-away", lag: [0.0, 3.0, 6.0], at: 0.0, way: 0.0, beat: 6.0, blink: 0.0, turns: false, moves: &[(GAZE_X, &[(0.0, 1.0, 4.5, 1.0), (16.0, 0.0, 3.0, 1.0)]), (GAZE_Y, &[(0.0, 0.6, 4.5, 1.0), (16.0, 0.0, 3.0, 1.0)]), (TURN, &[(0.0, 0.8, 2.6, 1.0), (16.0, 0.0, 2.2, 1.0)]), (NOD, &[(0.0, -0.3, 2.6, 1.0), (16.0, 0.0, 2.2, 1.0)]), (ROLL, &[(0.0, 0.3, 2.6, 1.0), (16.0, 0.0, 2.0, 1.0)])] },
    Gesture { name: "glance", lag: [0.0, 2.0, 4.0], at: 0.0, way: 0.0, beat: 4.5, blink: 0.0, turns: false, moves: &[(GAZE_X, &[(0.0, 0.8, 4.5, 1.0), (9.0, 0.0, 3.0, 1.0)]), (TURN, &[(0.0, 0.7, 4.5, 1.0), (10.0, 0.0, 2.4, 1.0)]), (NOD, &[(0.0, 0.25, 4.5, 1.0), (4.5, 0.0, 2.6, 1.0)])] },
    Gesture { name: "lean-in", lag: [1.0, 0.0, 2.0], at: 0.0, way: 1.0, beat: 6.0, blink: 0.0, turns: false, moves: &[(WIDE, &[(0.0, 0.25, 4.0, 1.0), (15.0, 0.0, 1.6, 1.0)]), (LEAN, &[(0.0, 1.0, 4.0, 1.0), (16.0, 0.0, 1.5, 1.0)]), (NOD, &[(0.0, 0.35, 4.0, 1.0), (16.0, 0.0, 1.6, 1.0)]), (LIFT, &[(0.0, -0.2, 4.0, 1.0), (16.0, 0.0, 1.6, 1.0)])] },
];
/// A cardboard pair of 3D glasses seen from the front: half of the card from its top middle to the nose, and the right
/// lens. The card is 1 to each side.
const CARD: [(f64, f64, f64); 6] = [(1.0, 0.31, 0.05), (1.0, -0.06, 0.015), (0.93, -0.07, 0.03), (0.9, -0.31, 0.26), (0.17, -0.31, 0.2), (0.09, -0.03, 0.09)];
const LENS: [(f64, f64, f64); 4] = [(0.84, 0.2, 0.09), (0.84, -0.2, 0.14), (0.14, -0.2, 0.2), (0.12, 0.2, 0.09)];
/// The right half of a controller, from its top middle to its bottom middle.
const GRIP: [(f64, f64, f64); 6] = [(0.03, 0.026, 0.008), (0.066, 0.032, 0.014), (0.088, 0.018, 0.016), (0.1, -0.036, 0.016), (0.076, -0.044, 0.016), (0.05, -0.014, 0.014)];
/// A black head, lit from above: a wide light just above its top that fades to black, a little short of the notch's own.
const SHADE: [(f64, Rgb); 4] = [(0.0, [85.0, 85.0, 95.0]), (0.3, [52.0, 52.0, 59.0]), (0.65, [28.0, 28.0, 32.0]), (1.0, [17.0, 17.0, 20.0])];
/// The colours of anger, crown to chin.
const COAL: [Rgb; 6] = [[255.0, 204.0, 66.0], [255.0, 128.0, 38.0], [250.0, 71.0, 31.0], [230.0, 36.0, 36.0], [201.0, 20.0, 51.0], [158.0, 13.0, 56.0]];
/// Watching a film, the light on the head is the screen's: it changes colour with the shots.
const SHOTS: [Rgb; 5] = [[104.0, 132.0, 214.0], [206.0, 150.0, 104.0], [92.0, 160.0, 186.0], [160.0, 108.0, 168.0], [214.0, 206.0, 198.0]];
const PAPER: [(f64, Rgb); 2] = [(0.0, WHITE), (1.0, [176.0, 176.0, 186.0])];
pub const WHITE: Rgb = [255.0; 3];
pub const AMBER: Rgb = [255.0, 159.0, 56.0];
fn mix(a: Rgb, b: Rgb, k: f64) -> Rgb { [0, 1, 2].map(|n| a[n] + (b[n] - a[n]) * k) }
fn stop_at(stops: &[(f64, Rgb)], at: f64) -> Rgb {
    let i = (1..stops.len() - 1).find(|&i| stops[i].0 >= at).unwrap_or(stops.len() - 1);
    let (a, b) = (stops[i - 1], stops[i]);
    mix(a.1, b.1, ((at - a.0) / (b.0 - a.0)).clamp(0.0, 1.0))
}
/// The heat at a place on the head, 0 the crown and 1 the chin: ripples of colour rush upwards.
fn heat_at(at: f64, t: f64) -> Rgb {
    let u = (at + 0.2 * (3.2 * (1.0 - 2.0 * at) - 1.44 * t).sin() + 0.04 * (t * 0.9).sin()).clamp(0.0, 1.0) * 5.0;
    let i = (u as usize).min(4);
    mix(COAL[i], COAL[i + 1], u - i as f64)
}

pub enum Paint { Flat(Rgb), /** Light from a point: `stops` run from one distance to the other. */ Lit { x: f64, y: f64, from: f64, to: f64, stops: Vec<(f64, Rgb)> } }
/// One thing to draw, in notch px from the mascot's middle, y down: a filled shape, or an open line `stroke` wide.
pub struct Shape { pub line: Vec<P>, pub paint: Paint, pub stroke: Option<f64>, pub alpha: f64 }
impl Shape {
    pub fn flat(line: Vec<P>, rgb: Rgb, alpha: f64) -> Self { Self { line, paint: Paint::Flat(rgb), stroke: None, alpha } }
    pub fn stroke(line: Vec<P>, rgb: Rgb, width: f64, alpha: f64) -> Self { Self { line, paint: Paint::Flat(rgb), stroke: Some(width), alpha } }
    /// Lit from just above its top.
    fn lit(line: Vec<P>, stops: &[(f64, Rgb)], alpha: f64) -> Self {
        let span = |f: fn(&P) -> f64| line.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let ((l, r), (t, b)) = (span(|p| p.0), span(|p| p.1));
        let tall = b - t;
        Self { paint: Paint::Lit { x: (l + r) / 2.0, y: t - 0.8 * tall, from: 0.8 * tall, to: 1.8 * tall, stops: stops.to_vec() }, line, stroke: None, alpha }
    }
}

// ---------------------------------------------------------------- how it looks and what it does
/// The choices in Settings → Mascot.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub square: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scene { Awake, Music, Film, Game, Timer, Sleep }

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind { #[default] Nothing, Words, Weather(Sky), Cover, Bars, Ring }
/// What stands at one end of the notch: a picture, or the words `a` (over `b` when there are two lines).
#[derive(Clone, Default, Debug)]
pub struct Side {
    pub kind: Kind, pub a: String, pub b: String,
    /// What it is about: new words on the same topic (the clock, a countdown) change in place, others take turns.
    pub topic: u64,
    pub size: f32, pub heavy: bool, pub alpha: f64,
    /// How full a ring is; nearly time (amber).
    pub part: f64, pub amber: bool,
}
impl Side {
    fn same(&self, o: &Side) -> bool { self.topic == o.topic && std::mem::discriminant(&self.kind) == std::mem::discriminant(&o.kind) }
    fn words(topic: u64, a: impl Into<String>, size: f32) -> Self { Self { kind: Kind::Words, a: a.into(), topic, size, alpha: 0.8, ..Default::default() } }
    fn two(topic: u64, a: impl Into<String>, b: impl Into<String>) -> Self { Self { b: b.into(), heavy: true, alpha: 0.95, ..Self::words(topic, a, 16.0) } }
    fn of(kind: Kind, topic: u64) -> Self { Self { kind, topic, alpha: 0.85, ..Default::default() } }
}
#[derive(Default)]
pub struct Slot { pub side: Side, leaving: bool, shown: Sprung }
impl Slot { pub fn shown(&self) -> f64 { self.shown.x.clamp(0.0, 1.0) } }
/// Topics; a song's is its own id, always larger (senses.rs).
const CLOCK: u64 = 1;
const WEATHER: u64 = 2;
const TIMER: u64 = 3;
const GAMING: u64 = 4;
const LEFT: u64 = 5;

/// A "z" of a sleeper on its way up.
struct Float { age: f64 }
#[derive(Default)]
struct Move { s: Sprung, to: f64, hz: f64, damping: f64, due: std::collections::VecDeque<(f64, f64, f64, f64)> }

pub struct Mascot {
    look: Look, head: Head, mood: Mood, feeling: Feeling, random: Dice,
    pose: [Sprung; POSE], gesture: [Move; PARTS], since: f64, way: f64, side: f64, greeted: &'static str,
    pop: Sprung, shut: Sprung, bend: Sprung, heat: Sprung, spikes: [Sprung; 9],
    clock: f64, blink_next: f64, blink_until: f64, blink_after: Option<f64>, open: f64,
    /// A glance of its own and when that changes; what it has to look at; then the gaze and the head on their way there.
    glance: Option<P>, glance_next: f64, heed: Option<P>, interest: f64, focus: [f64; 2], turned: [Sprung; 2], gaze: [Sprung; 2],
    scene: Scene, at: f64, on: [Sprung; 4], slip: f64, floats: Vec<Float>, float_next: f64,
    /// How long ago it was clicked, and the wobble that gave it (head tilt, radians).
    alone: f64, wobble: Sprung, /** The dance stops for a moment after a click: 1 is still. */ hush: Sprung, still: f64,
    /// Nobody uses the PC: it sleeps. How long someone has been back.
    drowsy: bool, back: f64,
    /// The song now on and how long ago it started; the timer's seconds, and how long ago it ran out.
    song: u64, song_at: f64, left: f64, rang: Option<f64>,
    /// Awake for this much longer whatever goes on: a file is dragged to the bump, and the greeting at start-up.
    called: f64, glad: f64, hidden: bool, born: f64,
    pub slots: [Slot; 2],
}
const MUSIC: usize = 0;
const SLEEP: usize = 1;
const WATCH: usize = 2;
const GAME: usize = 3;

/// Everything laid together: feeling, gesture, gaze and scene.
struct Pose {
    f: [f64; POSE], yaw: f64, pitch: f64, roll: f64, x: f64, y: f64, stretch: f64, zoom: f64, look: P, open: f64, bend: f64,
    glass: f64, phones: f64, pad: f64, steer: f64, fire: f64,
}
struct Outlines { head: Vec<P>, eyes: [Vec<P>; 2], band: Vec<P>, cups: Vec<Vec<P>>, spikes: Vec<[P; 3]>, card: Option<Card>, pad: Option<Pad> }
struct Card { card: Vec<P>, lenses: [Vec<P>; 2], arms: [Vec<P>; 2], glints: [Vec<P>; 2] }
struct Pad { body: Vec<P>, cross: [Vec<P>; 2], dots: [Vec<P>; 2] }

/// What it does when it is clicked, by what it is doing or how it feels. Never the same twice in a row.
fn greetings(scene: Scene, feeling: Feeling) -> &'static [&'static str] {
    match (scene, feeling) {
        (Scene::Music, _) => &["small-beat", "soft-nod", "hard-nod"],
        (Scene::Film, _) => &["glance", "lean-in"],
        (Scene::Game, _) => &["shake", "glance"],
        (Scene::Timer, _) => &["eye-lead", "glance"],
        (_, Feeling::Neutral) => &["up-nod", "tilt", "lean-in", "glance"],
        (_, Feeling::Warm) => &["body-lift", "up-nod", "soft-nod", "tilt"],
        (_, Feeling::Delighted) => &["body-lift", "take", "up-nod"],
        (_, Feeling::Unsure) => &["eye-lead", "tilt", "glance"],
        (_, Feeling::Deflated) => &["soft-nod", "look-away"],
        (_, Feeling::Disdainful) => &["look-away", "shake"],
        (_, Feeling::Angry) => &["shake", "hard-nod"],
    }
}
/// "24:59", or "1:05:00" from an hour on.
fn countdown(secs: f64) -> String {
    let s = secs.max(0.0).ceil() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
fn minutes(secs: f64) -> String { let m = (secs / 60.0).ceil().max(1.0) as u64; if m >= 100 { format!("{}h {:02}m", m / 60, m % 60) } else { format!("{m} min") } }

impl Mascot {
    pub fn new(seed: u64, look: Look) -> Self {
        let mut m = Self {
            look, head: CIRCLE, mood: Mood::new(seed, 12), feeling: Feeling::Neutral, random: Dice::new(seed.rotate_left(17) ^ 0x9e37),
            pose: POSES[0].map(Sprung::at), gesture: Default::default(), since: 9.0, way: -1.0, side: -1.0, greeted: "",
            pop: Sprung::default(), shut: Sprung::default(), bend: Sprung::default(), heat: Sprung::default(), spikes: Default::default(),
            clock: 0.0, blink_next: 2.0, blink_until: 0.0, blink_after: None, open: 1.0,
            glance: None, glance_next: 2.0, heed: None, interest: 0.0, focus: [0.0; 2], turned: Default::default(), gaze: Default::default(),
            scene: Scene::Awake, at: 0.0, on: Default::default(), slip: 0.0, floats: Vec::new(), float_next: 0.0,
            alone: 99.0, wobble: Sprung::default(), hush: Sprung::default(), still: 0.0, drowsy: false, back: 0.0, song: 0, song_at: 99.0, left: 0.0, rang: None, called: 0.0, glad: 0.0, hidden: true, born: -9.0,
            slots: Default::default(),
        };
        m.set(look);
        m
    }
    pub fn set(&mut self, look: Look) {
        self.look = look;
        self.head = if look.square { SQUARE } else { CIRCLE };
    }
    /// Where its head is, in notch px from the middle: aside, next to the words.
    pub fn x(&self) -> f64 { SEAT }
    pub fn clock(&self) -> f64 { self.clock }

    // ---- what the notch tells it
    /// Start-up: it pops in, glad, with a nod.
    pub fn greet(&mut self) { self.hidden = false; self.born = self.clock; self.glad = 2.3; self.gesture("up-nod"); }
    /// A file is dragged to the bump: it wakes and blinks once.
    pub fn call(&mut self) { self.hidden = false; self.called = 60.0; self.blink_next = self.clock + 0.35; }
    pub fn dismiss(&mut self) { self.called = 0.0; }
    /// Pop-in (scale, y offset, opacity): .6 s cubic-bezier(.34,1.56,.5,1), opaque at 55%.
    pub fn pop(&self) -> (f32, f32, f32) {
        if self.hidden { return (0.5, 10.0, 0.0); }
        let t = ((self.clock - self.born) / 0.6).clamp(0.0, 1.0) as f32;
        let e = crate::draw::bezier(0.34, 1.56, 0.5, 1.0, t);
        (0.5 + 0.5 * e, 10.0 * (1.0 - e), (t / 0.55).min(1.0))
    }
    /// Whether a click at `x` (notch px from the middle) is for it.
    pub fn at(&self, x: f64) -> bool { !self.hidden && (x - self.x()).abs() <= 33.0 }
    /// Clicked: it wobbles, and repeated clicks annoy it. A sleeper wakes.
    pub fn click(&mut self) {
        self.alone = 0.0;
        if self.scene == Scene::Music { self.still = HUSH; }
        // The greeting is over: the click's feeling shows at once.
        self.glad = 0.0;
        // Like jelly, whatever it is doing: the click has landed. Again before it is still: back the other way.
        self.wobble.v = if self.wobble.x > 0.0 { -WOBBLE } else { WOBBLE };
        if self.scene == Scene::Sleep { self.play(Scene::Awake); self.mood.event(Event::Woken); return; }
        let feeling = self.mood.click();
        self.feel(feeling);
        self.react();
    }
    /// Only slow idle motion now: half the frames are enough.
    pub fn slow(&self) -> bool {
        !self.hidden && self.since > 2.0 && self.clock - self.born > 0.6 && matches!(self.scene, Scene::Awake | Scene::Timer | Scene::Sleep)
            && matches!(self.feeling, Feeling::Neutral | Feeling::Warm | Feeling::Disdainful | Feeling::Deflated) && self.heat.x < 0.02 && self.slots.iter().all(|s| s.shown.v.abs() < 0.2)
    }

    // ---- what it does
    fn react(&mut self) {
        let pool = greetings(self.scene, self.feeling);
        let mut i = self.random.pick(pool.len());
        if pool[i] == self.greeted { i = (i + 1) % pool.len(); }
        self.greeted = pool[i];
        self.gesture(pool[i]);
    }
    fn feel(&mut self, feeling: Feeling) {
        if feeling == self.feeling { return; }
        let (a, b) = (PAD[feeling as usize], PAD[self.feeling as usize]);
        let far = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        self.pop.v += 4.5 * POSES[feeling as usize][POP] * (far / 0.5).min(1.0);
        self.feeling = feeling;
    }
    fn play(&mut self, scene: Scene) {
        if scene == self.scene { return; }
        if self.scene == Scene::Sleep { self.gesture("take"); }
        self.scene = scene;
        self.at = 0.0;
        self.float_next = if scene == Scene::Sleep { 4.6 } else { 0.5 };
        self.feel(Feeling::Neutral);
    }
    fn gesture(&mut self, name: &str) {
        let Some(q) = GESTURES.iter().find(|g| g.name == name) else { return };
        let [pleased, aroused, _] = PAD[self.feeling as usize];
        let (hi, lo) = (aroused.max(0.0), (-aroused).max(0.0));
        let size = (1.0 + 0.8 * hi + 0.4 * lo * (-pleased).max(0.0)) * (1.0 + 0.12 * (2.0 * self.random.roll() - 1.0));
        let long = (1.0 + 0.4 * lo) / (1.0 + hi) * (1.0 + 0.1 * (2.0 * self.random.roll() - 1.0));
        let sideways = |part: usize| matches!(part, ROLL | TURN | GAZE_X);
        if q.moves.iter().any(|m| sideways(m.0)) { self.side = -self.side; }
        let mut way = 1.0;
        if q.turns { self.way = -self.way; way = self.way; }
        self.since = 0.0;
        let after = |lag: f64, at: f64| (lag + at * long) / 24.0;
        self.blink_after = (q.blink > 0.0 && self.random.roll() < q.blink).then(|| after(q.lag[1], q.beat + 6.0));
        // The eyes squint into a nod and open after it.
        let reach = q.moves.iter().find(|m| m.0 == NOD).and_then(|m| m.1.iter().find(|k| k.0 == q.at)).map_or(0.0, |k| k.1.abs());
        let squints = q.way != 0.0 && reach > 0.0 && !q.moves.iter().any(|m| m.0 == WIDE);
        for part in 0..PARTS {
            self.gesture[part].due = if let Some(m) = q.moves.iter().find(|m| m.0 == part) {
                let scale = FULL[part] * size * if sideways(part) { self.side } else { way };
                m.1.iter().map(|&(at, to, hz, d)| (after(q.lag[LAG[part]], at), to * scale, (hz / long).min(20.0), d)).collect()
            } else if part == SQUINT && squints {
                [((after(q.lag[1], q.at) - 0.06).max(0.0), -q.way * way * reach * 0.5 * size, 5.0 / long, 1.25), (after(q.lag[1], q.beat + 2.0), 0.0, 3.0 / long, 1.0)].into()
            } else { [(0.0, 0.0, 2.2, 1.0)].into() };
        }
    }
    /// How much taller than usual spike i stands: flares run out along the row from the middle, and each spike flickers
    /// on its own clock.
    fn flick(&self, i: usize) -> f64 {
        let (n, b) = (i as f64 - 4.0, self.clock * 9.0);
        let flare = 0.5 + 0.5 * (b * 0.6 - n.abs() * 0.9).sin();
        0.5 * flare.powi(3) + 0.3 * (b * 1.3 + n * 2.4).sin() + 0.2 * (b * 2.9 + n * 5.1).sin()
    }

    // ---- time
    /// `timer`: seconds left on the running focus timer. `rang`: it has just run out.
    pub fn step(&mut self, dt: f64, world: &World, timer: Option<f64>, rang: bool) {
        self.mood.hour = world.hour;
        self.called = (self.called - dt).max(0.0);
        self.glad = (self.glad - dt).max(0.0);
        self.alone += dt;
        if rang { self.rang = Some(0.0); self.mood.event(Event::Done); self.gesture("take"); }
        if let Some(r) = &mut self.rang { *r += dt; if *r > 4.0 { self.rang = None; } }
        self.left = if self.rang.is_some() { 0.0 } else { timer.unwrap_or(0.0) };
        // Nobody at the PC: it gets drowsy. Someone back for a while wakes it.
        if world.unused { self.drowsy = true; self.back = 0.0; } else if self.drowsy { self.back += dt; if self.back > BACK { self.drowsy = false; } }
        if world.song != 0 && world.song != self.song { self.song_at = 0.0; self.mood.event(Event::Song); }
        self.song = world.song;
        self.song_at += dt;
        // The end of the timer comes first; then a game, a film, music; then the running timer.
        let scene = if self.called > 0.0 || self.glad > 0.0 { Scene::Awake }
            else if self.rang.is_some() || timer.is_some_and(|t| t <= 5.0) { Scene::Timer }
            else if world.game.is_some() { Scene::Game }
            else if let Some(m) = &world.media { if m.film { Scene::Film } else { Scene::Music } }
            else if timer.is_some() { Scene::Timer }
            else if self.drowsy && self.alone > DOZE { Scene::Sleep }
            else { Scene::Awake };
        self.play(scene);
        // The old thing goes back behind the head before the new one comes out.
        for (slot, want) in self.slots_now(world, timer).into_iter().enumerate() {
            let slot = &mut self.slots[slot];
            if slot.side.same(&want) { slot.side = want; slot.leaving = false; }
            else if slot.shown.x < 0.04 { *slot = Slot { side: want, ..Default::default() }; }
            else { slot.leaving = true; }
        }
        let n = (dt * 240.0).ceil().max(1.0) as usize;
        for _ in 0..n { self.tick(dt / n as f64, world.overload); }
    }
    /// What stands left and right of it now.
    fn slots_now(&self, w: &World, timer: Option<f64>) -> [Side; 2] {
        if self.hidden || self.called > 0.0 { return Default::default(); }
        let low = self.left <= 5.0;
        // Run out: it pulses.
        let wait = if self.rang.is_some() { 0.35 + 0.6 * (0.5 + 0.5 * (self.clock * 9.0).cos()) } else { 1.0 };
        let time = || Side::words(CLOCK, w.time.as_str(), 16.0);
        let running = || Side { amber: low, heavy: true, alpha: 0.9 * wait, ..Side::words(TIMER, countdown(self.left), 17.0) };
        let progress = w.media.as_ref().and_then(|m| m.progress());
        let cover = || Side::of(if w.cover.is_some() { Kind::Cover } else { Kind::Bars }, self.song);
        let weather = |size| w.weather.map(|(t, sky)| Side { a: format!("{t}°"), size, alpha: 0.8, ..Side::of(Kind::Weather(sky), WEATHER) });
        let played = |g: &super::senses::Game| minutes(g.since.elapsed().as_secs_f64());
        let far = || Side { size: 13.0, alpha: 0.75, ..time() };
        match (self.scene, &w.media, &w.game) {
            (Scene::Music, Some(m), _) => [Side::two(self.song, m.title.as_str(), m.artist.as_str()), if timer.is_some() { Side { size: 13.0, ..running() } } else { cover() }],
            (Scene::Film, Some(m), _) => [Side::two(self.song, m.title.as_str(), progress.map_or_else(|| m.artist.clone(), |(_, left)| minutes(left) + " left")), progress.map_or_else(far, |(part, _)| Side { part, ..Side::of(Kind::Ring, LEFT) })],
            (Scene::Game, _, Some(g)) => [Side::two(GAMING, g.name.as_str(), played(g) + " played"), far()],
            (Scene::Timer, ..) => [Side { amber: low, alpha: 0.95 * wait, ..Side::two(TIMER, countdown(self.left), if self.rang.is_some() { "Time is up" } else { "Timer" }) }, far()],
            (Scene::Sleep, ..) => [Side::default(), Side { alpha: 0.45, ..far() }],
            _ => [Side::two(CLOCK, w.time.as_str(), w.date.as_str()), weather(13.0).unwrap_or_default()],
        }
    }
    /// What the scene asks for: the feeling, and how far the eyes are shut (and bent into an arc).
    fn direct(&mut self, dt: f64, overload: bool) {
        let was = self.at;
        self.at += dt;
        let t = self.at;
        for (i, scene) in [(MUSIC, Scene::Music), (SLEEP, Scene::Sleep), (WATCH, Scene::Film), (GAME, Scene::Game)] { let on = self.scene == scene; self.on[i].step(on as u8 as f64, TAU * if on { 1.0 } else { 1.5 }, 0.8, dt); }
        let (mut shut, mut bend, mut slip) = (0.0, 0.0, 0.0);
        self.heed = None;
        // Set once, at the end: every change of feeling gives the head a push.
        let mut feeling = Feeling::Neutral;
        match self.scene {
            Scene::Music => {
                // Eyes closed, dancing. A new song: it opens them, glad, and looks at the cover.
                let peek = (0.18..2.34).contains(&self.song_at);
                if peek { feeling = Feeling::Delighted; }
                (shut, bend) = (!peek as u8 as f64, 1.0);
                if (0.25..1.7).contains(&self.song_at) { self.heed = Some((0.5, 0.02)); }
            }
            Scene::Sleep => { shut = (t > 3.3) as u8 as f64; bend = 0.55; }
            Scene::Film => {
                // No eyes behind the glasses, so the glasses tell it: they hop in a scare, shake with a laugh and slide
                // down in a sad scene. Then it watches quietly for a while.
                let (u, v) = (t % FILM, was % FILM);
                let now = |n: f64| v < n && u >= n;
                if now(1.0) { self.gesture("lean-in"); }
                if now(5.2) { self.gesture("take"); }
                if (8.0..10.8).contains(&u) { feeling = Feeling::Delighted; } else if (13.4..16.4).contains(&u) { feeling = Feeling::Deflated; }
                slip = if (5.2..5.42).contains(&u) { 0.03 } else if (8.2..10.6).contains(&u) { 0.007 * (TAU * 4.0 * u).sin() } else if (13.6..16.4).contains(&u) { -0.013 } else { 0.0 };
            }
            Scene::Timer => {
                let rang = self.rang;
                let close = rang.is_none() && self.left <= 5.0;
                if close { feeling = Feeling::Unsure; } else if rang.is_some_and(|r| r < 2.6) { feeling = Feeling::Delighted; }
                // It looks at the countdown as it starts and as it runs out.
                if (0.5..1.9).contains(&t) || close && (self.left > 3.4 || self.left < 1.6) || rang.is_some_and(|r| r < 0.2) { self.heed = Some((0.5, 0.0)); }
            }
            Scene::Game | Scene::Awake => {}
        }
        self.slip += (slip - self.slip) * (dt * 20.0).min(1.0);
        if self.scene == Scene::Sleep { self.mood.away(dt); }
        else if self.scene != Scene::Awake {
            // Clicked while it is busy: for a moment it shows that feeling, with open eyes.
            if let Some(f) = self.mood.away(dt) { feeling = f; shut = 0.0; }
        }
        else if self.glad > 0.0 || self.called > 0.0 { self.mood.away(dt); feeling = if self.glad > 0.0 { Feeling::Delighted } else { Feeling::Warm }; }
        else { feeling = self.mood.step(dt, overload); }
        self.feel(feeling);
        for slot in &mut self.slots { let on = !slot.leaving && slot.side.kind != Kind::Nothing; slot.shown.step(on as u8 as f64, if on { 11.0 } else { 20.0 }, 0.85, dt); }
        self.still = (self.still - dt).max(0.0);
        self.hush.step((self.still > 0.0) as u8 as f64, TAU * 1.5, 1.0, dt);
        self.wobble.step(0.0, TAU * 2.6, 0.24, dt);
        self.shut.step(shut, if self.scene == Scene::Sleep { 7.0 } else { 15.0 }, 1.0, dt);
        self.bend.step(bend, 12.0, 1.0, dt);
        // "z"s float up beside a sleeper's head.
        let asleep = self.scene == Scene::Sleep;
        if asleep && t >= self.float_next {
            self.float_next = t + 1.3;
            self.floats.push(Float { age: 0.0 });
        }
        for f in &mut self.floats { f.age += dt * if asleep { 1.0 } else { 3.0 }; }
        self.floats.retain(|f| f.age < 3.4);
    }
    fn tick(&mut self, dt: f64, overload: bool) {
        self.direct(dt, overload);
        self.since += dt;
        for m in &mut self.gesture {
            while let Some(&(at, to, hz, damping)) = m.due.front() { if at > self.since { break; } m.due.pop_front(); (m.to, m.hz, m.damping) = (to, hz, damping); }
            m.s.step(m.to, TAU * m.hz, m.damping, dt);
        }
        self.clock += dt;
        let to = POSES[self.feeling as usize];
        for i in 0..POP {
            let (speed, damping) = match i { BOUNCE | DART | TREMBLE => (1.0, 1.0), HEAD_WIDE | HEAD_TALL | RISE | BOW | LIE | NEAR => (1.15, 0.7), _ => (1.5, 1.0) };
            self.pose[i].step(to[i], 4.74 / 0.7 * speed, damping, dt);
        }
        self.pop.step(0.0, TAU * 3.1, 0.3, dt);
        let angry = self.feeling == Feeling::Angry;
        self.heat.step(angry as u8 as f64, if angry { 9.0 } else { 6.0 }, 0.75, dt);
        // Each on its own loose spring, a little faster or slower than its neighbours', so the row never moves as one.
        for i in 0..9 {
            let to = if angry { 1.0 + self.flick(i) } else { 0.0 };
            let s = &mut self.spikes[i];
            s.step(to, TAU * if angry { 3.8 } else { 1.1 } * (1.0 + 0.22 * (i as f64 * 2.4 + 1.0).sin()), 0.32, dt);
            if s.x < 0.0 { *s = Sprung::default(); }
        }
        // Small glances of its own: every 2 to 5 s it looks a little to one side for .6 to 1.6 s. The pointer is never
        // followed. None while a gesture or unsure's darting already moves the eyes.
        let free = matches!(self.scene, Scene::Awake | Scene::Film | Scene::Timer) && self.since > 1.5 && self.feeling != Feeling::Unsure;
        if !free { self.glance = None; self.glance_next = self.glance_next.max(self.clock + 1.0); }
        else if self.clock >= self.glance_next {
            let r = &mut self.random;
            if self.glance.take().is_some() { self.glance_next = self.clock + 2.0 + 3.0 * r.roll(); }
            else { self.glance = Some((if r.roll() < 0.5 { -1.0 } else { 1.0 } * (0.18 + 0.22 * r.roll()), -0.1 + 0.25 * r.roll())); self.glance_next = self.clock + 0.6 + r.roll(); }
        }
        // The eyes go first (5 Hz), the head follows (2.4 Hz).
        let s = self.heed.or(self.glance);
        self.interest = approach(self.interest, if s.is_some() { 0.45 } else { 0.0 }, dt, 0.9);
        let rate = 25.3 * if s.is_some() { 2.0 } else { 0.2 + self.interest };
        let to = s.map_or([0.0; 2], |(x, y)| [x, y]);
        for k in 0..2 {
            self.focus[k] = approach(self.focus[k], to[k], dt, rate);
            self.turned[k].step(self.focus[k], TAU * 2.76, 0.9, dt);
            self.gaze[k].step(((self.focus[k] - self.turned[k].x) * 2.2).clamp(-1.0, 1.0), TAU * 5.75, 0.95, dt);
        }
        // Blink: shut for .11 s every 1.4 to 3.6 s, closing faster than it opens.
        if self.blink_after.is_some_and(|b| self.since >= b) { self.blink_after = None; self.blink_until = self.clock + 0.11; self.blink_next = self.blink_next.max(self.clock + 1.4); }
        if self.clock >= self.blink_next { self.blink_until = self.clock + 0.11; self.blink_next = self.clock + 1.4 + 2.2 * self.random.roll(); }
        let lid = if self.clock < self.blink_until { 0.0 } else { 1.0 };
        self.open = approach(self.open, lid, dt, if lid < self.open { 30.0 } else { 12.0 });
    }

    // ---- its shape now
    fn now(&self) -> Pose {
        let t = self.clock;
        let mut f = self.pose.map(|s| s.x);
        let g = |part: usize| self.gesture[part].s.x;
        let (wide, squint) = (held(g(WIDE), 1.0, 1.6), held(g(SQUINT), 1.0, 1.5));
        f[EYE_SIZE] *= (1.0 + 0.2 * wide) * (1.0 + 0.06 * squint);
        f[EYE_TALL] *= (1.0 + 0.08 * wide) * (1.0 + 0.12 * squint);
        f[LID_TOP] += 0.5 * wide;
        f[LID_LOW] += 0.5 * wide;
        let bounce = f[BOUNCE] * (t * 5.2).sin().abs();
        let tremble = f[TREMBLE] * (t * 41.0).sin() * (0.6 + 0.4 * (t * 7.3).sin());
        let dart = f[DART] * (5.0 * (t * 2.3).sin()).tanh() * (0.75 + 0.25 * (t * 0.9).sin());
        let own = self.turned[0].x;
        let free = own.abs().max(1.0);
        let turn = held(own + held(g(TURN), 0.6, 1.0), free, free + 0.2);
        // The head slides a little the way it turns, dips as it nods, and breathes.
        let breath = (t * 1.5).sin();
        let shut = self.shut.x.clamp(0.0, 1.0);
        let mut p = Pose {
            yaw: turn * 38.0 * PI / 180.0, pitch: self.turned[1].x * 0.398 - f[BOW] - g(NOD), roll: f[LIE] + g(ROLL) + 0.1 * self.interest * (self.focus[0] * 3.0).clamp(-1.0, 1.0),
            x: turn * 0.03 + 0.0035 * tremble, y: 0.35 * (self.turned[1].x * 0.022 + f[RISE] + g(LIFT)) - 0.05 * (f[BOW] + g(NOD)) + 0.01 * bounce + 0.0012 * breath,
            stretch: (0.1 * self.pop.x + 0.04 * bounce + 0.008 * breath).exp(), zoom: 1.0 + 0.25 * (0.021 * self.interest + f[NEAR] + g(LEAN)),
            look: (held(g(GAZE_X), 1.2, 2.0) + self.gaze[0].x + dart, f[LOOK_Y] + held(g(GAZE_Y), 1.2, 2.0) + self.gaze[1].x + 0.3 * dart),
            open: self.open * (1.0 - shut), bend: self.bend.x * shut, glass: self.on[WATCH].x, phones: self.on[MUSIC].x, pad: self.on[GAME].x, steer: 0.0, fire: self.heat.x.max(0.0), f,
        };
        p.roll += self.wobble.x;
        p.x += 0.05 * self.wobble.x;
        p.stretch *= (-0.35 * self.wobble.x.abs()).exp();
        let (music, sleep, game) = (p.phones, self.on[SLEEP].x, p.pad);
        // Not while it is angry, either: a dance would look wrong.
        let music = music * (1.0 - self.hush.x.clamp(0.0, 1.0)) * (1.0 - p.fire.clamp(0.0, 1.0));
        if music > 0.001 {
            // Nods on the beat, sways over four of them.
            let (beat, sway) = ((0.5 + 0.5 * (TAU * t / BEAT).cos()).powi(2), (TAU * t / (BEAT * 4.0)).sin());
            p.roll += music * 0.15 * sway;
            p.x += music * 0.016 * sway;
            p.y -= music * (0.014 * beat + 0.008);
            p.pitch -= music * 0.09 * beat;
            p.stretch *= (-0.045 * music * beat).exp();
        }
        if sleep > 0.001 {
            // Nods off, jerks up, then rests its chin on the notch's edge and breathes.
            let u = if self.scene == Scene::Sleep { self.at } else { 99.0 };
            let (deep, air) = (smooth((u - 3.4) / 1.4), (TAU * t / 3.4).sin());
            p.f[LID_TOP] = p.f[LID_TOP].min(2.0 - sleep * (2.0 - keys(u, &[(0.0, 2.0), (0.5, 1.0), (1.3, 0.1), (1.5, 0.9), (2.0, 0.8), (3.2, -0.2)])));
            p.roll += sleep * keys(u, &[(0.0, 0.0), (1.3, 0.1), (1.5, -0.05), (2.0, 0.0), (3.4, 0.12), (4.6, 0.2)]);
            p.y += sleep * (keys(u, &[(0.0, 0.0), (1.3, -0.022), (1.5, 0.004), (2.0, 0.0), (3.4, -0.03), (4.6, -0.052)]) + 0.004 * deep * air);
            p.pitch -= sleep * 0.12 * deep;
            p.stretch *= (sleep * deep * 0.022 * air).exp();
        }
        if game > 0.001 {
            // Leans into its turns. Its eyes stay its own.
            p.steer = 0.6 * (t * 1.7).sin() + 0.4 * (t * 3.1 + 1.0).sin();
            p.roll += game * 0.07 * p.steer;
            p.x += game * 0.008 * p.steer;
            p.y += game * 0.014;
        }
        p.y -= 0.012 * p.fire;
        p.zoom *= 1.0 - 0.05 * p.fire;
        p.f[EYE_SIZE] *= 1.0 - 0.5 * p.glass.clamp(0.0, 1.0);
        p
    }
    /// Everything's outline. The eyes are found by walking out from their middle, then laid on the head and turned with it.
    fn outlines(&self, p: &Pose) -> Outlines {
        let e = self.head;
        let f = &p.f;
        let narrow = 1.0 / p.stretch.sqrt();
        let (w, h) = (e.wide * f[HEAD_WIDE] * narrow, e.half * f[HEAD_TALL] * p.stretch);
        let (sr, cr) = p.roll.sin_cos();
        let put = |x: f64, y: f64| ((cr * x + sr * y + p.x) * p.zoom, (cr * y - sr * x + p.y) * p.zoom);
        let pw = |v: f64| v.signum() * v.abs().powf(2.0 / e.n);
        // The head's edge over x.
        let skin = |x: f64| h * (1.0 - (x.abs() / w).min(1.0).powf(e.n)).powf(1.0 / e.n);
        let head = (0..96).map(|i| { let (s, c) = (i as f64 / 96.0 * TAU).sin_cos(); put(w * pw(c), h * pw(s)) }).collect();
        let ((sy, cy), (sp, cp)) = (p.yaw.sin_cos(), p.pitch.sin_cos());
        let on_head = |x: f64, y: f64| {
            let row = w * (1.0 - (y.abs() / h).clamp(0.0, 1.0).powf(e.n)).powf(1.0 / e.n);
            let z = 0.9 * (row * row - x * x).max(0.0).sqrt();
            put(cy * x + sy * z, cp * y + sp * (cy * z - sy * x))
        };
        let eye = |side: f64| {
            let size = f[EYE_SIZE] * (1.0 + f[UNEVEN] * if side > 0.0 { 1.0 } else { -0.4 });
            let (ew, eh) = (e.w * size, e.h * size);
            let mean = (ew * eh).sqrt();
            let o = p.open;
            let mix = |a: f64, b: f64| a + (b - a) * o;
            let (hw, hh) = (mix(ew.max(1.2 * mean) * (1.0 - 0.12 * p.bend), ew * f[EYE_WIDE]), mix(0.16 * mean * (1.0 + 0.75 * p.bend), eh * f[EYE_TALL]));
            let (awake, rise, k) = (smooth((o - 0.2) / 0.6), eh / 1.22, 0.25 * ew.min(eh / 1.22));
            let smax = |a: f64, b: f64| { let t = (0.5 + 0.5 * (a - b) / k).clamp(0.0, 1.0); b + (a - b) * t + k * t * (1.0 - t) };
            // A rounded box (or a dash when shut), cut by two lids whose corners are rounded.
            let inside = |x: f64, y: f64| {
                let corner = e.corner * size;
                let r = hw.min(hh).min(corner + if y > 0.0 { f[ROUND].clamp(0.0, 1.0) * (hw - corner) } else { 0.0 });
                let (qx, qy) = (x.abs() - hw + r, y.abs() - hh + r);
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                let d = smax(d, y - rise * (2.0 + (f[LID_TOP] - 2.0) * awake + f[LID_LEAN] * side * x / ew));
                smax(d, rise * (-2.0 - (f[LID_LOW] - 2.0) * awake) - y) < 0.0
            };
            // Walk out from the middle of what the lids leave open, and take back most of how far that pushes the eye off centre.
            let (base, most) = (e.h * f[EYE_SIZE] / 1.22, e.h * f[EYE_SIZE] * f[EYE_TALL]);
            let (top, low) = (most.min(base * (2.0 + (f[LID_TOP] - 2.0) * awake)), most.min(base * (2.0 + (f[LID_LOW] - 2.0) * awake)));
            let from = o * (top - low) / 2.0;
            let cx = side * e.x * f[HEAD_WIDE] * narrow + p.look.0 * 0.0864 * e.wide;
            let mid = e.y + p.look.1 * 0.048 * e.half - 0.6 * from;
            (0..72).map(|i| {
                let (uy, ux) = (i as f64 / 72.0 * TAU).sin_cos();
                let (mut lo, mut hi) = (0.0, 4.0 * e.w.max(e.h));
                for _ in 0..12 { let m = (lo + hi) / 2.0; if inside(ux * m, from + uy * m) { lo = m; } else { hi = m; } }
                on_head(cx + ux * lo * narrow, mid + (from + uy * lo + p.bend * 0.0085 * (2.0 * (ux * lo / (1.35 * e.w)).powi(2) - 0.9)) * p.stretch)
            }).collect::<Vec<P>>()
        };
        // Anger: nine spikes straight up from the top of the head, swaying a little; on a round head they follow it most of the way.
        let size = (e.wide * e.half).sqrt() / 0.155;
        let spikes = self.spikes.iter().enumerate().filter(|(_, s)| s.x >= 0.02).map(|(i, s)| {
            let n = i as f64 - 4.0;
            let pitch = 1.6 * w / 9.0;
            let (x, high, deep) = (n * pitch, 0.034 * size * s.x, 0.03);
            let tall = high + (0.15 * (h - skin(x))).min(high);
            let half = 0.5 * pitch * ((tall + deep) / tall).min(1.8);
            let sway = 0.1 * (self.clock * 4.5 + n * 1.7).sin() * tall;
            [put(x - half, skin(x) - deep), put(x + sway, skin(x) + tall), put(x + half, skin(x) - deep)]
        }).collect();
        // Film: a flat card before the head, turned with it, and an arm from each end back to the ear.
        let card = (p.glass > 0.01).then(|| {
            let (up, cw, front) = (e.y + 0.004 + (1.0 - p.glass) * 0.09 + self.slip, e.wide * 1.05, 0.085);
            let flat = |x: f64, y: f64, z: f64| put(cy * x + sy * z, cp * (y + up) + sp * z);
            let lay = |l: &[P]| l.iter().map(|&(x, y)| flat(x * cw, y * cw, front)).collect::<Vec<P>>();
            let lenses = [soft(&mirror(&LENS)), soft(&LENS)];
            let slide = p.yaw * 1.6 + 0.12 * (self.at * 0.9).sin();
            let glint = |i: usize| { let v = |(x, y): P| x - if i == 1 { 0.48 } else { -0.48 } + 0.75 * y - slide; lay(&cut(&cut(&lenses[i], |q| v(q) + 0.13), |q| 0.07 - v(q))) };
            Card {
                card: lay(&soft(&both(&CARD))), glints: [glint(0), glint(1)], lenses: [lay(&lenses[0]), lay(&lenses[1])],
                arms: [-1.0, 1.0].map(|d| vec![flat(d * cw, 0.2 * cw, front), flat(d * cw, 0.2 * cw, 0.0), flat(d * cw, 0.02 * cw, 0.0), flat(d * cw, -0.05 * cw, front)]),
            }
        });
        // Music: a band over the head and a cup on each ear.
        let (mut band, mut cups) = (Vec::new(), Vec::new());
        if p.phones > 0.01 {
            let (up, gap) = ((1.0 - p.phones) * 0.09, 0.0085);
            band = (0..=40).map(|i| { let (s, c) = ((4.0 + i as f64 * 4.3) * PI / 180.0).sin_cos(); put((w + gap) * pw(c), (h + gap) * pw(s) + up) }).collect();
            cups = [-1.0, 1.0].map(|d| block(d * (w + 0.004) - 0.0135, -0.032 + up, 0.027, 0.06, 0.011).into_iter().map(|(x, y)| put(x, y)).collect()).into();
        }
        // Game: a controller held before the chin, turned with the game.
        let pad = (p.pad > 0.01).then(|| {
            let (sa, ca) = (0.16 * p.steer).sin_cos();
            let by = -0.076 - (1.0 - p.pad) * 0.09;
            let lay = |l: &[P]| l.iter().map(|&(x, y)| put(ca * x + sa * y, ca * y - sa * x + by)).collect::<Vec<P>>();
            let bar = |x: f64, y: f64| lay(&[(-0.052 - x, 0.0085 + y), (-0.052 + x, 0.0085 + y), (-0.052 + x, 0.0085 - y), (-0.052 - x, 0.0085 - y)]);
            Pad { body: lay(&soft(&both(&GRIP))), cross: [bar(0.014, 0.0045), bar(0.0045, 0.014)], dots: [lay(&round(0.043, 0.004, 0.0062, 14)), lay(&round(0.06, 0.0135, 0.0062, 14))] }
        });
        Outlines { head, eyes: [eye(-1.0), eye(1.0)], band, cups, spikes, card, pad }
    }
    /// The mascot, back to front, in notch px from its own middle.
    pub fn shapes(&self) -> Vec<Shape> {
        let p = self.now();
        let o = self.outlines(&p);
        let m = |l: &[P]| l.iter().map(|&(x, y)| (x * UNIT, 1.5 - y * UNIT)).collect::<Vec<P>>();
        let low = |l: &[P], d: f64| l.iter().map(|&(x, y)| (x, y + d)).collect::<Vec<P>>();
        let mut out = Vec::new();
        let mut stops = SHADE.to_vec();
        let screen = p.glass.clamp(0.0, 1.0).max(0.8 * p.pad.clamp(0.0, 1.0));
        if screen > 0.01 {
            let u = self.at / 1.7;
            let i = u as usize;
            let light = mix(SHOTS[(i + SHOTS.len() - 1) % SHOTS.len()], SHOTS[i % SHOTS.len()], smooth(u.fract() * 5.0));
            for (at, c) in &mut stops { *c = mix(*c, light, screen * 0.42 * (1.0 - *at).powf(1.3)); }
        }
        let hot = p.fire.clamp(0.0, 1.0);
        if hot > 0.01 { stops = (0..13).map(|i| { let at = i as f64 / 12.0; (at, mix(stop_at(&stops, at), heat_at(at, self.clock), hot)) }).collect(); }
        // The spikes are the crown's own colour, paler to the tip.
        for s in &o.spikes { out.push(Shape::lit(m(s), &[(0.0, mix(stops[0].1, WHITE, 0.3)), (0.7, stops[0].1), (1.0, stops[0].1)], 1.0)); }
        let music = (p.phones * 1.3).clamp(0.0, 1.0);
        if !o.band.is_empty() { out.push(Shape::stroke(m(&o.band), [233.0, 233.0, 236.0], 3.0, music)); }
        out.push(Shape::lit(m(&o.head), &stops, 1.0));
        for c in &o.cups { out.push(Shape::lit(m(c), &PAPER, music)); }
        if p.glass < 0.95 { for e in &o.eyes { out.push(Shape::flat(m(e), WHITE, 1.0)); } }
        if let Some(c) = &o.card {
            let a = (p.glass * 1.2).clamp(0.0, 1.0);
            let card = m(&c.card);
            for l in &c.arms { out.push(Shape::flat(m(l), [150.0, 150.0, 160.0], a)); }
            out.push(Shape::flat(low(&card, 1.1), [112.0, 112.0, 124.0], a));
            out.push(Shape::lit(card, &[(0.0, WHITE), (1.0, [214.0, 214.0, 221.0])], a));
            for (i, rgb) in [[0.0, 174.0, 219.0], [222.0, 6.0, 10.0]].into_iter().enumerate() {
                let lens = m(&c.lenses[i]);
                out.push(Shape::flat(low(&lens, -0.6), [24.0, 24.0, 30.0], a));
                out.push(Shape::flat(lens, rgb, a));
                if c.glints[i].len() > 2 { out.push(Shape::flat(m(&c.glints[i]), WHITE, a * 0.26)); }
            }
        }
        if let Some(g) = &o.pad {
            let (a, ink, body) = ((p.pad * 1.3).clamp(0.0, 1.0), [44.0, 44.0, 52.0], m(&g.body));
            out.push(Shape::flat(low(&body, 1.0), [112.0, 112.0, 124.0], a));
            out.push(Shape::lit(body, &[(0.0, WHITE), (1.0, [206.0, 206.0, 214.0])], a));
            for l in &g.cross { out.push(Shape::flat(m(l), ink, a)); }
            // Its buttons go down one after the other.
            let down = (self.clock * 5.0) as usize % 3;
            for (i, l) in g.dots.iter().enumerate() { out.push(Shape::flat(m(l), if i == down { [255.0, 92.0, 70.0] } else { ink }, a)); }
        }
        out
    }
    /// The "z"s beside it.
    pub fn floating(&self) -> Vec<Shape> {
        const INK: Rgb = [236.0, 236.0, 238.0];
        let mut out = Vec::new();
        for f in &self.floats {
            let u = f.age / 3.4;
            let a = (f.age / 0.4).min(1.0).min((3.4 - f.age) / 0.9).max(0.0) * 0.85;
            let (z, x, y) = (2.0 + 2.6 * u, 30.0 + 20.0 * u + 2.0 * (u * 5.0).sin(), 10.0 - 32.0 * u);
            out.push(Shape::stroke([(-z, -z), (z, -z), (-z, z), (z, z)].map(|(i, j)| (x + i, y + j)).to_vec(), INK, 1.8, a));
        }
        out
    }
}

/// The weather in colour, its middle at (x, 0), `z` times its 16 px.
pub fn weather_icon(sky: Sky, x: f64, z: f64, alpha: f64) -> Vec<Shape> {
    const SUN: Rgb = [255.0, 200.0, 52.0];
    let mut out = Vec::new();
    let mut at = |l: Vec<P>, rgb: Rgb| out.push(Shape::flat(l.into_iter().map(|(a, b)| (x + a * z, b * z)).collect(), rgb, alpha));
    let cloud = |dy: f64| [round(-4.0, 2.6 + dy, 3.1, 28), round(0.4, 0.6 + dy, 4.1, 28), round(4.6, 2.8 + dy, 2.9, 28), block(-4.5, 1.9 + dy, 10.0, 3.8, 1.1)];
    match sky {
        Sky::Sun => { at(round(0.0, 0.0, 4.6, 28), SUN); for i in 0..8 { let (s, c) = (i as f64 * PI / 4.0).sin_cos(); at(round(7.2 * c, 7.2 * s, 1.0, 10), SUN); } }
        Sky::Partly => { at(round(-3.5, -4.0, 4.2, 28), SUN); for l in cloud(0.0) { at(l, [228.0, 234.0, 244.0]); } }
        Sky::Cloud => for l in cloud(-1.0) { at(l, [214.0, 220.0, 232.0]); },
        Sky::Rain => { for l in cloud(-2.6) { at(l, [176.0, 190.0, 212.0]); } for (a, b) in [(-3.4, 6.0), (0.4, 7.4), (4.2, 6.0)] { at(block(a - 0.8, b - 1.8, 1.6, 3.6, 0.5), [74.0, 168.0, 255.0]); } }
        Sky::Moon => at((0..40).map(|i| if i < 24 { let (s, c) = (0.62 + i as f64 / 23.0 * 5.04).sin_cos(); (6.0 * c, 6.0 * s) } else { let (s, c) = (5.2 - (i - 24) as f64 / 15.0 * 4.12).sin_cos(); (2.9 + 4.1 * c, 4.1 * s) }).collect(), [255.0, 224.0, 140.0]),
    }
    out
}
/// The four bars of a playing song, from their middle.
pub fn bars(t: f64, alpha: f64) -> Vec<Shape> {
    [7.0, 11.0, 9.0, 6.0].into_iter().enumerate().map(|(n, tall)| {
        let k = n as f64;
        let beat = (0.5 + 0.5 * (TAU * (t / BEAT - k * 0.09)).cos()).powi(2);
        let h = 4.0 + tall * beat + 3.0 * (0.5 + 0.5 * (t * (5.0 + k * 1.3) + k * 2.0).sin());
        Shape::flat(block(-8.75 + k * 5.0, -h / 2.0, 2.5, h, 0.8), WHITE, alpha)
    }).collect()
}
/// A ring `part` full, its middle at (x, 0).
pub fn ring(x: f64, part: f64, rgb: Rgb, alpha: f64) -> Vec<Shape> {
    let arc = |n: f64| (0..41).map(|j| { let (s, c) = ((j as f64 / 40.0 * n - 0.25) * TAU).sin_cos(); (x + 10.5 * c, 10.5 * s) }).collect::<Vec<P>>();
    let mut out = vec![Shape::stroke(arc(1.0), WHITE, 2.6, alpha * 0.19)];
    if part > 0.005 { out.push(Shape::stroke(arc(part.min(1.0)), rgb, 2.6, alpha)); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::senses::{Game, Media};
    const LOOK: Look = Look { square: false };
    fn mascot(look: Look) -> Mascot { let mut m = Mascot::new(0x1234_5678_9abc, look); m.hidden = false; m }
    fn run(m: &mut Mascot, secs: f64, w: &World) { for _ in 0..(secs * 60.0) as usize { m.step(1.0 / 60.0, w, None, false); } }
    fn song(id: u64, film: bool) -> World { World { song: id, media: Some(Media { film, title: "A Song".into(), artist: "Someone".into(), ..Default::default() }), ..Default::default() } }
    fn game() -> World { World { game: Some(Game { name: "A Game".into(), since: std::time::Instant::now() }), ..Default::default() } }

    /// Every scene with clicks, and every feeling with all of them, with both heads: nothing leaves the notch
    /// (64 px tall), but for the tips of the flames and for a little at its lower edge, which cuts it off.
    #[test]
    fn it_stays_inside_the_notch_whatever_it_does() {
        // What is still faded is on its way in: the headphones come down from above.
        let check = |m: &Mascot, what: &str| for s in m.shapes().into_iter().filter(|s| s.alpha > 0.99) { for (x, y) in &s.line {
            assert!(x.is_finite() && y.is_finite() && x.abs() < 46.0 && *y < if what == "game" { 39.0 } else { 35.0 } && *y > if m.feeling == Feeling::Angry { -37.0 } else { -33.0 }, "{what}: {x} {y}");
        } };
        for square in [false, true] {
            let look = Look { square };
            for (name, w) in [("music", song(100, false)), ("film", song(101, true)), ("game", game())] {
                let mut m = mascot(look);
                for i in 0..(24 * 60) { if i % 110 == 109 { m.click(); } m.step(1.0 / 60.0, &w, None, false); if i % 3 == 0 { check(&m, name); } }
            }
            for f in [Feeling::Neutral, Feeling::Warm, Feeling::Unsure, Feeling::Delighted, Feeling::Deflated, Feeling::Disdainful, Feeling::Angry] {
                let mut m = mascot(look);
                for g in &GESTURES { m.gesture(g.name); for i in 0..90 { m.tick(1.0 / 60.0, false); m.mood.now = Feeling::Neutral; m.feel(f); if i % 3 == 0 { check(&m, g.name); } } }
            }
        }
    }
    #[test]
    fn it_rests_dances_watches_and_plays() {
        let mut m = mascot(LOOK);
        run(&mut m, 3.0, &World::default());
        assert!(m.scene == Scene::Awake && m.shapes().len() == 3, "a head and two eyes");
        let w = song(100, false);
        run(&mut m, 1.2, &w);
        assert!(m.scene == Scene::Music && m.feeling == Feeling::Delighted && m.shut.x < 0.1, "a new song: it looks up");
        run(&mut m, 3.5, &w);
        assert!(m.shut.x > 0.95 && m.on[MUSIC].x > 0.95 && m.slots[0].side.a == "A Song" && m.slots[0].side.b == "Someone" && m.slots[1].side.kind == Kind::Bars, "then dances");
        // Clicked: it opens its eyes, annoyed, then dances on.
        m.click();
        m.click();
        run(&mut m, 1.0, &w);
        assert!(m.scene == Scene::Music && m.feeling == Feeling::Disdainful && m.shut.x < 0.1);
        run(&mut m, 6.5, &w);
        assert!(m.feeling == Feeling::Neutral && m.shut.x > 0.95);
        run(&mut m, 3.0, &song(101, true));
        assert!(m.scene == Scene::Film && m.on[WATCH].x > 0.95 && m.on[MUSIC].x < 0.05);
        // A film on, a game starts: the game.
        let mut both = game(); both.media = song(101, true).media;
        run(&mut m, 2.0, &both);
        assert!(m.scene == Scene::Game && m.slots[0].side.a == "A Game" && m.slots[0].side.b == "1 min played");
        m.click();
        m.click();
        assert_eq!(m.feeling, Feeling::Disdainful);
        run(&mut m, 7.0, &both);
        assert!(m.scene == Scene::Game && m.feeling == Feeling::Neutral, "a click's feeling ends in a game too");
        run(&mut m, 2.0, &World::default());
        assert!(m.scene == Scene::Awake && m.on.iter().all(|s| s.x < 0.05));
    }
    #[test]
    fn it_sleeps_while_nobody_is_there_and_a_click_wakes_it() {
        let away = World { unused: true, ..Default::default() };
        let mut m = mascot(LOOK);
        run(&mut m, 8.0, &away);
        assert!(m.scene == Scene::Sleep && m.shut.x > 0.95 && !m.floats.is_empty() && m.slow());
        m.click();
        run(&mut m, 1.0, &World::default());
        assert!(m.scene == Scene::Awake && m.shut.x < 0.2);
        run(&mut m, 30.0, &World::default());
        assert_eq!(m.scene, Scene::Awake, "someone is there");
        // Not clicked: someone back for a while wakes it too.
        run(&mut m, 8.0, &away);
        assert_eq!(m.scene, Scene::Sleep);
        run(&mut m, 15.0, &World::default());
        assert_eq!(m.scene, Scene::Sleep);
        run(&mut m, 6.0, &World::default());
        assert_eq!(m.scene, Scene::Awake);
        // Music keeps it awake.
        let mut w = song(100, false); w.unused = true;
        run(&mut m, 5.0, &w);
        assert_eq!(m.scene, Scene::Music);
    }
    #[test]
    fn the_timer_worries_it_at_the_end_and_pleases_it_when_done() {
        let w = song(100, false);
        let mut m = mascot(LOOK);
        run(&mut m, 5.0, &w);
        m.step(0.016, &w, Some(700.0), false);
        assert_eq!(m.scene, Scene::Music, "music and a timer: it keeps dancing");
        for _ in 0..60 { m.step(0.016, &w, Some(699.2), false); }
        assert_eq!(m.slots[1].side.a, "11:40", "with the countdown next to it");
        for _ in 0..60 { m.step(0.016, &w, Some(4.0), false); }
        assert!(m.scene == Scene::Timer && m.feeling == Feeling::Unsure && m.slots[0].side.amber);
        m.step(0.016, &w, None, true);
        for _ in 0..30 { m.step(0.016, &w, None, false); }
        assert!(m.feeling == Feeling::Delighted && m.slots[0].side.a == "0:00");
        run(&mut m, 5.0, &w);
        assert_eq!(m.scene, Scene::Music);
        assert_eq!([countdown(59.2), countdown(3600.0), minutes(30.0), minutes(7200.0)], ["1:00", "1:00:00", "1 min", "2h 00m"]);
    }
    #[test]
    fn only_a_click_on_the_head_is_for_it() {
        // The head is on the left, two lines next to it.
        let mut m = mascot(LOOK);
        run(&mut m, 2.0, &song(100, false));
        assert!(m.at(-101.0) && m.at(-125.0) && !m.at(-55.0) && !m.at(0.0));
        assert!(m.slots[0].side.a == "A Song" && m.slots[0].side.b == "Someone");
    }
    #[test]
    fn a_click_makes_it_wobble_for_a_moment() {
        for w in [World::default(), song(100, false), song(101, true), game(), World { unused: true, ..Default::default() }] {
            let mut m = mascot(LOOK);
            run(&mut m, 7.0, &w);
            let (mut most, mut turns, mut was) = (0.0f64, 0, 0.0);
            m.click();
            for _ in 0..120 {
                m.step(1.0 / 60.0, &w, None, false);
                most = most.max(m.wobble.x.abs());
                if was * m.wobble.x < 0.0 { turns += 1; }
                was = m.wobble.x;
            }
            assert!((0.06..0.14).contains(&most) && turns >= 1 && m.wobble.x.abs() < 0.01, "{most} {turns} {}", m.wobble.x);
        }
    }
    #[test]
    fn a_click_during_the_greeting_counts() {
        let mut m = mascot(LOOK);
        m.greet();
        run(&mut m, 0.5, &World::default());
        assert_eq!(m.feeling, Feeling::Delighted);
        for _ in 0..3 { let was = m.feeling; m.click(); run(&mut m, 1.0, &World::default()); assert_ne!(m.feeling, was); }
    }
    #[test]
    fn a_click_stops_the_dance_for_a_moment() {
        let w = song(100, false);
        let mut m = mascot(LOOK);
        run(&mut m, 8.0, &w);
        let sway = |m: &mut Mascot| { let mut most = 0.0f64; for _ in 0..30 { m.step(1.0 / 60.0, &w, None, false); most = most.max(m.now().roll.abs()); } most };
        let before = sway(&mut m);
        m.click();
        run(&mut m, 0.6, &w);
        assert!(m.hush.x > 0.9, "{}", m.hush.x);
        run(&mut m, 2.5, &w);
        assert!(m.hush.x < 0.1 && m.scene == Scene::Music && before > 0.05);
    }
    #[test]
    fn it_does_not_dance_while_angry() {
        let w = song(100, false);
        let mut m = mascot(LOOK);
        run(&mut m, 8.0, &w);
        for _ in 0..3 { m.click(); }
        run(&mut m, 1.5, &w);
        assert!(m.feeling == Feeling::Angry && m.heat.x > 0.9);
        let mut most = 0.0f64;
        for _ in 0..90 { m.step(1.0 / 60.0, &w, None, false); most = most.max(m.wobble.x.abs()); }
        // Only the click's own shake is left, and that is over.
        assert!(m.feeling == Feeling::Angry && most < 0.02 && m.now().roll.abs() < 0.02, "{most} {}", m.now().roll);
    }
    #[test]
    fn clicking_never_plays_the_same_gesture_twice_in_a_row() {
        let mut m = mascot(LOOK);
        let mut last = "";
        for _ in 0..30 { m.click(); assert_ne!(m.greeted, last); last = m.greeted; run(&mut m, 2.5, &World::default()); }
    }
}
