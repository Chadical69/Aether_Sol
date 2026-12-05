use serde::{Deserialize, Serialize};

pub const BANDS: [f32; 10] = [31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterKind { Peak, LowShelf, HighShelf }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EqFilter {
    pub kind: FilterKind,
    pub frequency: f32,
    pub gain: f32,
    pub q: f32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Effects {
    pub eq: [f32; 10],
    pub filters: Vec<EqFilter>,
    pub preamp: f32,
    pub bass: f32,
    pub width: f32,
    pub surround: f32,
    pub balance: f32,
    pub replay_gain: bool,
    pub fade_in: f32,
    pub fade_out: f32,
    pub speed: f32,
}

impl Default for Effects {
    fn default() -> Self {
        Self { eq: [0.0; 10], filters: Vec::new(), preamp: 0.0, bass: 0.0, width: 1.0, surround: 0.0, balance: 0.0,
            replay_gain: false, fade_in: 0.0, fade_out: 0.0, speed: 1.0 }
    }
}

struct Biquad { b: [f64; 3], a: [f64; 2], state: [[f64; 2]; 2] }

impl Biquad {
    fn new(kind: FilterKind, frequency: f32, gain: f32, q: f32, rate: u32) -> Self {
        let w = std::f64::consts::TAU * f64::from(frequency) / f64::from(rate);
        let (sin, cos) = w.sin_cos();
        let a = 10.0_f64.powf(f64::from(gain) / 40.0);
        let alpha = sin / (2.0 * f64::from(q));
        let sum = a + 1.0;
        let diff = a - 1.0;
        let edge = 2.0 * a.sqrt() * alpha;
        let (b, denominator) = match kind {
            FilterKind::Peak => ([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
                [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a]),
            FilterKind::LowShelf => ([
                a * (sum - diff * cos + edge), 2.0 * a * (diff - sum * cos), a * (sum - diff * cos - edge)
            ], [sum + diff * cos + edge, -2.0 * (diff + sum * cos), sum + diff * cos - edge]),
            FilterKind::HighShelf => ([
                a * (sum + diff * cos + edge), -2.0 * a * (diff + sum * cos), a * (sum + diff * cos - edge)
            ], [sum - diff * cos + edge, 2.0 * (diff - sum * cos), sum - diff * cos - edge]),
        };
        let [a0, a1, a2] = denominator;
        Self { b: b.map(|coefficient| coefficient / a0), a: [a1 / a0, a2 / a0], state: [[0.0; 2]; 2] }
    }
    fn process(&mut self, x: f64, ch: usize) -> f64 {
        let z = &mut self.state[ch];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

pub struct Processor {
    filters: Vec<Biquad>,
    effects: Effects,
    gain: f32,
    ambience: Vec<f32>,
    ambience_cursor: usize,
}

impl Processor {
    pub fn new(effects: Effects, rate: u32, track_gain: f32) -> Self {
        let mut filters = Vec::new();
        for (i, frequency) in BANDS.into_iter().enumerate() {
            let base = if effects.filters.is_empty() { effects.eq[i] } else { 0.0 };
            let gain = base + if i < 2 { effects.bass } else { 0.0 };
            if gain.abs() > 0.001 {
                filters.push(Biquad::new(FilterKind::Peak, frequency.min(rate as f32 * 0.46), gain.clamp(-18.0, 18.0), 1.4, rate));
            }
        }
        for filter in effects.filters.iter().take(32) {
            if (10.0..=24000.0).contains(&filter.frequency) && filter.frequency < rate as f32 * 0.5
                && (-30.0..=30.0).contains(&filter.gain) && filter.gain.abs() > 0.001
                && (0.1..=20.0).contains(&filter.q)
            {
                filters.push(Biquad::new(filter.kind, filter.frequency, filter.gain, filter.q, rate));
            }
        }
        let gain = 10.0_f32.powf((effects.preamp.clamp(-24.0, 12.0) + if effects.replay_gain { track_gain.clamp(-24.0, 12.0) } else { 0.0 }) / 20.0);
        let ambience = if effects.surround > 0.0 { vec![0.0; (rate as usize * 13 / 1_000).max(1)] } else { Vec::new() };
        Self { filters, effects, gain, ambience, ambience_cursor: 0 }
    }
    pub fn frame(&mut self, mut frame: [f32; 2], position: f64, duration: f64) -> [f32; 2] {
        for (i, sample) in frame.iter_mut().enumerate() {
            let mut value = if sample.is_finite() { f64::from(*sample) } else { 0.0 };
            for filter in &mut self.filters {
                value = filter.process(value, i);
            }
            *sample = if value.is_finite() { value.clamp(-1.0e12, 1.0e12) as f32 } else { 0.0 };
        }
        let mid = (frame[0] + frame[1]) * 0.5;
        let difference = (frame[0] - frame[1]) * 0.5;
        let mut side = difference * self.effects.width.clamp(0.0, 2.0);
        if !self.ambience.is_empty() {
            // The delayed difference widens the stereo image while canceling in a mono downmix.
            side += self.ambience[self.ambience_cursor] * self.effects.surround.clamp(0.0, 1.0) * 0.35;
            self.ambience[self.ambience_cursor] = difference;
            self.ambience_cursor = (self.ambience_cursor + 1) % self.ambience.len();
        }
        let fade_in = if self.effects.fade_in > 0.0 { (position as f32 / self.effects.fade_in).clamp(0.0, 1.0) } else { 1.0 };
        let fade_out = if self.effects.fade_out > 0.0 && duration > 0.0 { ((duration - position) as f32 / self.effects.fade_out).clamp(0.0, 1.0) } else { 1.0 };
        let gain = self.gain * fade_in * fade_out;
        let balance = self.effects.balance.clamp(-1.0, 1.0);
        [(gain * (mid + side) * (1.0 - balance.max(0.0))).clamp(-1.0, 1.0),
         (gain * (mid - side) * (1.0 + balance.min(0.0))).clamp(-1.0, 1.0)]
    }
}

