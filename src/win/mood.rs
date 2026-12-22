//! The mascot's mood. Joy and energy wander slowly, like a person's, and show now and then as a feeling. It is random,
//! but each feeling comes from where the mood is, so it cannot jump from sad to overjoyed. Anger is never random: it
//! takes repeated clicks, being woken again and again, or a PC that is overloaded. Study: prototypes/mascot-eyes-study.html.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Feeling { Neutral, Warm, Unsure, Delighted, Angry, Deflated, Disdainful }
pub const FEELINGS: usize = 7;

/// A small random generator of its own, so that tests can repeat a day.
pub struct Dice(u64);
impl Dice {
    pub fn new(seed: u64) -> Self { Self(seed | 1) }
    /// 0 to 1.
    pub fn roll(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as f64 / (1u64 << 53) as f64 }
    pub fn pick(&mut self, n: usize) -> usize { ((self.roll() * n as f64) as usize).min(n - 1) }
}

/// Where each feeling sits in a mood: joy, then energy, both -1 to 1.
const PLACES: [(Feeling, f64, f64); 5] = [(Feeling::Warm, 0.5, -0.05), (Feeling::Delighted, 0.75, 0.6), (Feeling::Unsure, -0.2, 0.35), (Feeling::Disdainful, -0.5, -0.05), (Feeling::Deflated, -0.5, -0.65)];

/// What happens around it, and how far that moves its joy and energy.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event { Song, Done, Woken }
impl Event { fn moves(self) -> (f64, f64) { match self { Self::Song => (0.25, 0.2), Self::Done => (0.4, 0.35), Self::Woken => (-0.25, -0.15) } } }

/// Anger over an overloaded PC comes once, then rests this long (s): a build may run for an hour.
const VENTED: f64 = 600.0;
/// Clicks closer together than this (s) are repeated ones.
const REPEATED: f64 = 3.0;

pub struct Mood {
    pub now: Feeling, pub hour: u32,
    joy: f64, energy: f64, aim: (f64, f64, f64), temper: f64,
    /// Seconds the overload has bothered it, and when it last got angry about one.
    hot: f64, vented: f64,
    /// The feeling shown now was asked for with a click.
    picked: bool,
    left: f64, wait: f64, seen: [f64; FEELINGS], clock: f64, poked: f64, clicks: u32, wakes: Vec<f64>, pub dice: Dice,
}
impl Mood {
    pub fn new(seed: u64, hour: u32) -> Self {
        let mut dice = Dice::new(seed);
        let wait = 5.0 + 5.0 * dice.roll();
        let mut m = Self { now: Feeling::Neutral, hour, picked: false, joy: 0.15, energy: 0.0, aim: (0.0, 0.0, 0.0), temper: 0.0, hot: 0.0, vented: -VENTED, left: 0.0, wait, seen: [-999.0; FEELINGS], clock: 0.0, poked: -9.0, clicks: 0, wakes: Vec::new(), dice };
        m.energy = m.day();
        m
    }
    /// How awake it is at this hour.
    fn day(&self) -> f64 { match self.hour { 0..=5 => -0.55, 6..=9 => 0.1, 10..=16 => 0.2, 17..=20 => 0.0, _ => -0.3 } }
    fn show(&mut self, feeling: Feeling, secs: f64) { self.now = feeling; self.left = secs; self.seen[feeling as usize] = self.clock; self.picked = false; }
    pub fn event(&mut self, event: Event) {
        let (joy, energy) = event.moves();
        self.joy = (self.joy + joy).clamp(-1.0, 1.0);
        self.energy = (self.energy + energy).clamp(-1.0, 1.0);
        self.wait = self.wait.min(1.5);
        if event == Event::Woken {
            let now = self.clock;
            self.wakes.retain(|t| now - t < 600.0);
            self.wakes.push(now);
            if self.wakes.len() >= 3 { self.temper = 1.3; self.wakes.clear(); }
        }
    }
    /// A click on the mascot. Repeated ones annoy it, always in this order: neutral, disdainful, angry.
    pub fn click(&mut self) -> Feeling {
        if self.now == Feeling::Angry { return self.now; }
        if self.clock - self.poked >= REPEATED || self.clicks == 3 { self.clicks = 0; }
        self.poked = self.clock;
        self.clicks += 1;
        let (feeling, secs) = [(Feeling::Neutral, 3.0), (Feeling::Disdainful, 6.0), (Feeling::Angry, 5.5)][self.clicks as usize - 1];
        self.show(feeling, secs);
        self.picked = true;
        // A click is not the moment for a mood of its own.
        self.wait = self.wait.max(secs);
        feeling
    }
    /// Time passes: the mood wanders to a new place every 1 to 3 minutes and takes most of a minute to get there.
    fn drift(&mut self, dt: f64) {
        self.clock += dt;
        self.aim.2 -= dt;
        if self.aim.2 <= 0.0 { self.aim = (0.05 + (2.0 * self.dice.roll() - 1.0) * 0.85, (2.0 * self.dice.roll() - 1.0) * 0.65, 60.0 + 120.0 * self.dice.roll()); }
        let k = 1.0 - (-dt / 45.0).exp();
        self.joy += (self.aim.0 - self.joy) * k;
        self.energy += ((self.day() + self.aim.1).clamp(-1.0, 1.0) - self.energy) * k;
        self.temper *= (-dt / 14.0).exp();
    }
    /// Music, a film, a game, the timer and sleep have a face of their own: only a feeling asked for with a click shows
    /// there. It comes back from them at rest.
    pub fn away(&mut self, dt: f64) -> Option<Feeling> {
        self.drift(dt);
        self.hot = 0.0;
        self.left -= dt;
        if self.picked && self.left > 0.0 { return Some(self.now); }
        self.picked = false;
        self.now = Feeling::Neutral;
        None
    }
    /// `overload`: the PC has been working flat out for a while.
    pub fn step(&mut self, dt: f64, overload: bool) -> Feeling {
        self.drift(dt);
        // An overload shows in steps: unsure, then disdainful, then angry.
        self.hot = if overload && self.clock - self.vented >= VENTED { self.hot + dt } else { 0.0 };
        let heat = if self.hot > 0.0 { 0.35 + self.hot / 12.0 } else { 0.0 };
        if heat >= 1.0 || self.temper >= 1.0 {
            if heat >= 1.0 { self.vented = self.clock; }
            self.show(Feeling::Angry, 5.5);
            self.temper = 0.0;
            return self.now;
        }
        if !self.picked && self.now != Feeling::Angry && heat >= 0.35 { self.show(if heat >= 0.65 { Feeling::Disdainful } else { Feeling::Unsure }, 1.5); return self.now; }
        if self.now != Feeling::Neutral {
            self.left -= dt;
            if self.left > 0.0 { return self.now; }
            // After anger it sulks a little.
            if self.now == Feeling::Angry { self.joy = self.joy.min(-0.35); self.energy -= 0.3; self.show(Feeling::Deflated, 3.5); return self.now; }
            self.picked = false;
            self.now = Feeling::Neutral;
            self.wait = 12.0 + 22.0 * self.dice.roll();
            return self.now;
        }
        self.picked = false;
        self.wait -= dt;
        if self.wait <= 0.0 {
            // Nearer feelings are likelier. One shown lately is less so, and often it shows nothing (the last, fixed share).
            let odds = PLACES.map(|(f, joy, energy)| (-((self.joy - joy).powi(2) + (self.energy - energy).powi(2)) / 0.32).exp() * (0.1 + (self.clock - self.seen[f as usize]) / 120.0).min(1.0));
            let mut at = self.dice.roll() * (odds.iter().sum::<f64>() + 0.12);
            let shown = PLACES.iter().zip(odds).find(|(_, o)| { at -= o; at <= 0.0 }).map(|(p, _)| p.0);
            match shown { Some(f) => { let secs = 3.5 + 4.0 * self.dice.roll(); self.show(f, secs) } None => self.wait = 8.0 + 10.0 * self.dice.roll() }
        }
        self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Twelve days of eight hours left alone: every feeling but anger is used, most of the time it is at rest, and it
    /// hardly ever goes from a low one straight to overjoyed.
    #[test]
    fn a_mood_uses_every_feeling_but_is_never_angry_without_a_cause() {
        let mut time = [0.0f64; FEELINGS];
        let (mut shown, mut jumps) = (0, 0);
        for day in 0..12u64 {
            let mut m = Mood::new(0x5eed + day * 7919, 9);
            let mut before: Option<(Feeling, f64)> = None;
            let mut was = Feeling::Neutral;
            for i in 0..(8 * 3600 * 10) {
                let t = i as f64 * 0.1;
                m.hour = 9 + (t / 3600.0) as u32;
                let f = m.step(0.1, false);
                time[f as usize] += 0.1;
                if f != was && f != Feeling::Neutral {
                    shown += 1;
                    let low = |f| matches!(f, Feeling::Deflated | Feeling::Disdainful);
                    if let Some((b, at)) = before { if t - at < 40.0 && (low(b) && f == Feeling::Delighted || low(f) && b == Feeling::Delighted) { jumps += 1; } }
                    before = Some((f, t));
                }
                was = f;
            }
        }
        let all: f64 = time.iter().sum();
        assert_eq!(time[Feeling::Angry as usize], 0.0);
        for f in [Feeling::Warm, Feeling::Unsure, Feeling::Delighted, Feeling::Deflated, Feeling::Disdainful] { assert!(time[f as usize] / all > 0.005, "{f:?} {:?}", time); }
        assert!((0.6..0.95).contains(&(time[0] / all)), "{:?}", time);
        assert!(jumps * 25 < shown, "{jumps} of {shown}");
    }
    fn run(m: &mut Mood, secs: f64, overload: bool) -> Vec<Feeling> {
        let mut seen = vec![m.now];
        for _ in 0..(secs * 60.0) as usize { let f = m.step(1.0 / 60.0, overload); if seen.last() != Some(&f) { seen.push(f); } }
        seen
    }
    #[test]
    fn clicks_go_from_neutral_to_disdainful_to_angry() {
        use Feeling::{Angry, Deflated, Disdainful, Neutral, Warm};
        for gap in [0.2, 2.8] {
            let mut m = Mood::new(7, 12);
            m.show(Warm, 5.0);
            for want in [Neutral, Disdainful, Angry] { assert_eq!(m.click(), want); assert_eq!(run(&mut m, gap, false), [want]); }
            assert_eq!(m.click(), Angry);
            assert!(run(&mut m, 12.0, false).contains(&Deflated), "then it sulks");
            assert_eq!([m.click(), m.click()], [Neutral, Disdainful], "and it starts over");
        }
        // Now and then is no bother.
        let mut m = Mood::new(7, 12);
        for _ in 0..40 { assert_eq!(m.click(), Neutral); run(&mut m, 3.1, false); }
        run(&mut m, 4.0, false);
        assert_eq!([m.click(), m.click()], [Neutral, Disdainful]);
        // While it is busy a click shows for a while too.
        assert_eq!(m.away(1.0), Some(Disdainful));
        assert!(m.away(6.0).is_none() && m.now == Neutral);
    }
    #[test]
    fn it_is_angry_about_an_overload_once_and_about_the_third_waking() {
        let mut m = Mood::new(3, 12);
        let seen = run(&mut m, 500.0, true);
        assert_eq!(seen.iter().filter(|f| **f == Feeling::Angry).count(), 1, "{seen:?}");
        assert!(run(&mut m, 200.0, true).contains(&Feeling::Angry), "ten minutes later it may be again");
        let mut m = Mood::new(3, 12);
        for n in 1..=3 { m.event(Event::Woken); assert_eq!(run(&mut m, 5.0, false).contains(&Feeling::Angry), n == 3); }
    }
}
