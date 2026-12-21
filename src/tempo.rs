//! Estimate cadence from a short phrase, then move the beat clock toward it.
//! A fresh burst must provide three intervals. No fake first inter-key interval.

const START_DELAY: f32 = 0.30;
const MAX_RISE: f32 = 14.;
const MAX_FALL: f32 = 11.5;

struct Cadence {
    last: Option<u64>,
    gaps: [f32; 6],
    len: usize,
    span: f32,
    period: f32,
    age: f32,
}

impl Cadence {
    fn new() -> Self {
        Self {
            last: None,
            gaps: [0.; 6],
            len: 0,
            span: 0.,
            period: 0.,
            age: 10.,
        }
    }

    fn press(&mut self, micros: u64) {
        let dt = self
            .last
            .map_or(2., |last| micros.saturating_sub(last) as f32 * 1e-6);
        if dt < 0.033 {
            return;
        }
        self.last = Some(micros);
        self.age = 0.;
        if dt > 0.93 || (dt > 0.68 && self.period > 0. && dt > self.period * 3.) {
            self.span = 0.;
            self.len = 0;
            self.period = 0.;
            return;
        }
        self.span = (self.span + dt).min(2.);
        self.gaps.rotate_right(1);
        self.gaps[0] = dt.max(0.06);
        self.len = (self.len + 1).min(self.gaps.len());
        if self.len < 3 {
            return;
        }
        let mut scratch = self.gaps;
        let gaps = &mut scratch[..self.len];
        gaps.sort_unstable_by(f32::total_cmp);
        // Exclude the shortest and longest gaps from the core estimate.
        // Blend in recent intervals so a real change of pace still comes through.
        let core = &gaps[1..gaps.len() - 1];
        let typical = core.iter().sum::<f32>() / core.len() as f32;
        let latest = (self.gaps[0] + self.gaps[1]) * 0.5;
        self.period = 0.76 * typical + 0.24 * latest.clamp(typical * 0.6, typical * 1.7);
    }

    fn pace(&mut self, dt: f32) -> f32 {
        self.age = (self.age + dt).min(10.);
        if self.len < 3 || self.span + self.age < START_DELAY {
            return 0.;
        }
        // Short pauses between words should not bend the groove.
        let hold = (self.period * 1.65 + 0.1).clamp(0.48, 0.9);
        let late = ((self.age - hold) / 0.55).clamp(0., 1.);
        let active = 1. - late * late * (3. - 2. * late);
        // A few rapid taps are weaker evidence than a sustained run.
        let evidence = (self.len - 2) as f32 / 4.;
        let confidence = evidence * evidence * (self.span / 0.65).min(1.);
        let pace = ((self.period.recip() - 1.55) / 10.1).clamp(0., 1.);
        active * confidence * pace
    }
}

pub struct Tempo {
    cadence: Cadence,
    low: f32,
    high: f32,
    bpm: f32,
    speed: f32,
}

impl Tempo {
    pub fn new(low: f32, high: f32) -> Self {
        Self {
            cadence: Cadence::new(),
            low,
            high,
            bpm: low,
            speed: 0.,
        }
    }
    pub fn tap(&mut self, micros: u64) {
        self.cadence.press(micros);
    }
    pub fn bpm(&self) -> f32 {
        self.bpm
    }
    pub fn step(&mut self, dt: f32) {
        let target = self.low + (self.high - self.low) * self.cadence.pace(dt);
        let delta = target - self.bpm;
        // Overdamped tracking with a velocity limit in BPM/s. The slew itself
        // is smoothed, so changes in target never introduce tempo steps.
        let requested = (delta / 0.68).clamp(-MAX_FALL, MAX_RISE);
        self.speed += (requested - self.speed) * (1. - (-dt / 0.155).exp());
        self.bpm = (self.bpm + self.speed * dt).clamp(self.low, self.high);
        if delta.abs() < 0.025 && self.speed.abs() < 0.055 {
            self.bpm = target;
            self.speed = 0.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(ms: usize, press: impl Fn(usize) -> bool) -> Vec<f32> {
        let mut c = Tempo::new(65., 118.);
        (0..=ms)
            .map(|i| {
                if press(i) {
                    c.tap(i as u64 * 1000);
                }
                c.step(0.001);
                c.bpm()
            })
            .collect()
    }
    #[test]
    fn isolated_keys_pairs_and_triples_do_not_move_tempo() {
        let trace = run(8000, |t| {
            matches!(t, 0 | 1500 | 1700 | 3200 | 3300 | 3450 | 6000)
        });
        assert!(trace.iter().all(|b| *b == 65.));
        let burst = run(3000, |t| t <= 240 && t % 80 == 0);
        assert!(burst.iter().copied().fold(65., f32::max) < 67.5);
    }
    #[test]
    fn smooth_rise_hold_and_release() {
        let trace = run(12000, |t| t <= 5500 && t % 100 == 0);
        println!(
            "10 keys/s then silence, 500 ms steps: {:.1?}",
            trace.iter().step_by(500).collect::<Vec<_>>()
        );
        assert_eq!(trace[299], 65.);
        assert!((65.1..68.).contains(&trace[500]));
        assert!((68.0..75.).contains(&trace[1000]));
        assert!((104.0..111.).contains(&trace[5000]));
        assert!((trace[5900] - trace[5500]).abs() < 0.3);
        assert!(trace[7500] < 97. && trace[7500] > 87.);
        assert!((trace[12000] - 65.).abs() < 0.1);
        for i in 100..trace.len() {
            let diff = trace[i] - trace[i - 100];
            assert!((-1.17..=1.42).contains(&diff), "{diff} at {i}");
        }
    }
    #[test]
    fn adapts_to_a_slower_typist_without_a_sawtooth() {
        let trace = run(11000, |t| {
            (t < 4600 && t % 100 == 0) || (t >= 4600 && t % 400 == 0)
        });
        assert!(trace[4450] > 103. && trace[8000] < 83.);
        assert!(trace[10000] > 68. && trace[10000] < 72.);
        assert!((trace[10000] - trace[10800]).abs() < 0.3);
    }
    #[test]
    fn stray_press_cannot_restart_a_rundown() {
        let quiet = run(8500, |t| t <= 4500 && t % 100 == 0);
        let stray = run(8500, |t| (t <= 4500 && t % 100 == 0) || t == 5400);
        for i in 5400..8500 {
            assert!(stray[i] <= quiet[i] + 0.01);
        }
    }

    #[test]
    fn tempo_is_independent_of_output_rate() {
        let result = [24000, 44100, 48000, 96000].map(|rate| {
            let mut c = Tempo::new(64., 118.);
            let mut next = 0;
            for frame in (0_u64..rate * 3).step_by(32) {
                if frame >= next {
                    c.tap(next * 1_000_000 / rate);
                    next += rate / 8;
                }
                c.step(32. / rate as f32);
            }
            c.bpm()
        });
        for v in result {
            assert!((v - result[0]).abs() < 0.2);
        }
    }
}
