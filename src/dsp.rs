use serde::{Deserialize, Serialize};

pub const BANDS: [f32; 10] = [31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Effects {
    pub eq: [f32; 10],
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
        Self { eq: [0.0; 10], preamp: 0.0, bass: 0.0, width: 1.0, surround: 0.0, balance: 0.0,
            replay_gain: false, fade_in: 0.0, fade_out: 0.0, speed: 1.0 }
    }
}

#[derive(Clone, Copy, Default)]
struct Peak { b: [f32; 3], a: [f32; 2], state: [[f32; 2]; 2] }

impl Peak {
    fn new(frequency: f32, gain: f32, rate: u32) -> Self {
        let w = std::f32::consts::TAU * frequency.min(rate as f32 * 0.46) / rate as f32;
        let a = 10.0_f32.powf(gain.clamp(-18.0, 18.0) / 40.0);
        let alpha = w.sin() / 2.8;
        let norm = 1.0 + alpha / a;
        let middle = -2.0 * w.cos() / norm;
        Self { b: [(1.0 + alpha * a) / norm, middle, (1.0 - alpha * a) / norm],
            a: [middle, (1.0 - alpha / a) / norm], state: [[0.0; 2]; 2] }
    }
    fn process(&mut self, x: f32, ch: usize) -> f32 {
        let z = &mut self.state[ch];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

pub struct Processor {
    peaks: [Peak; 10],
    active: [bool; 10],
    effects: Effects,
    gain: f32,
    ambience: Vec<f32>,
    ambience_cursor: usize,
}

impl Processor {
    pub fn new(effects: Effects, rate: u32, track_gain: f32) -> Self {
        let gains: [f32; 10] = std::array::from_fn(|i| effects.eq[i] + if i < 2 { effects.bass } else { 0.0 });
        let peaks = std::array::from_fn(|i| Peak::new(BANDS[i], gains[i], rate));
        let active = gains.map(|gain| gain.abs() > 0.001);
        let gain = 10.0_f32.powf((effects.preamp.clamp(-24.0, 12.0) + if effects.replay_gain { track_gain.clamp(-24.0, 12.0) } else { 0.0 }) / 20.0);
        let ambience = if effects.surround > 0.0 { vec![0.0; (rate as usize * 13 / 1_000).max(1)] } else { Vec::new() };
        Self { peaks, active, effects, gain, ambience, ambience_cursor: 0 }
    }
    pub fn frame(&mut self, mut frame: [f32; 2], position: f64, duration: f64) -> [f32; 2] {
        for (i, sample) in frame.iter_mut().enumerate() {
            if !sample.is_finite() { *sample = 0.0; }
            for (peak, active) in self.peaks.iter_mut().zip(self.active) {
                if active { *sample = peak.process(*sample, i); }
            }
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

