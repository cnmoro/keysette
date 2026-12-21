//! Estimate cadence from a short phrase, then ease the whole band toward it.
//! A fresh burst must provide three intervals. No fake first inter-key interval.

const START_DELAY: f64 = 0.30;
const MAX_RISE: f64 = 7.5;
const MAX_FALL: f64 = 5.5;

fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

struct Cadence {
    last: Option<u64>,
    gaps: [f64; 6],
    len: usize,
    span: f64,
    period: f64,
    age: f64,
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

    fn hold(&self) -> f64 {
        (self.period * 1.5 + 0.13).clamp(0.65, 0.90)
    }

    fn press(&mut self, micros: u64) {
        let dt = self
            .last
            .map_or(2., |last| micros.saturating_sub(last) as f64 * 1e-6);
        if dt < 0.033 {
            return;
        }
        self.last = Some(micros);
        if dt >= 0.90 {
            self.span = 0.;
            self.len = 0;
            return;
        }
        if dt >= self.hold() {
            // Allow a word boundary without losing the estimate, but wait
            // for the following interval before ending a release.
            return;
        }
        self.span = (self.span + dt).min(2.);
        self.gaps.rotate_right(1);
        self.gaps[0] = dt.max(0.06);
        self.len = (self.len + 1).min(self.gaps.len());
        if self.len < 3 {
            return;
        }
        // Only confirmed activity resets the release timer. One stray press
        // after a pause must not buy another hold or restart a climb.
        self.age = 0.;
        let mut scratch = self.gaps;
        let gaps = &mut scratch[..self.len];
        gaps.sort_unstable_by(f64::total_cmp);
        let core = &gaps[1..gaps.len() - 1];
        let typical = core.iter().sum::<f64>() / core.len() as f64;
        // The median responds to two slower intervals but ignores one long
        // word boundary or an unusually close pair of keys.
        let mut recent = [self.gaps[0], self.gaps[1], self.gaps[2]];
        recent.sort_unstable_by(f64::total_cmp);
        self.period = 0.76 * typical + 0.24 * recent[1];
    }

    // Return the target fraction of the tempo range and how strongly to
    // pursue it. Coast between words before easing back toward rest.
    fn drive(&mut self, dt: f64) -> (f64, f64) {
        self.age = (self.age + dt).min(10.);
        let hold = self.hold();
        if self.age >= hold {
            return (0., smoothstep((self.age - hold) / 0.70));
        }
        if self.len < 3 || self.span + self.age < START_DELAY {
            return (0., 0.);
        }
        let evidence = (self.len - 2) as f64 / 4.;
        let confidence = evidence * evidence * (self.span / 0.65).min(1.);
        let pace = ((self.period.recip() - 1.55) / 10.1).clamp(0., 1.);
        let late = (self.period * 1.65).clamp(0.18, 0.65);
        (
            confidence * pace,
            smoothstep((hold - self.age) / (hold - late)),
        )
    }
}

pub struct Tempo {
    cadence: Cadence,
    low: f64,
    range: f64,
    ramp: f64,
    glide: f64,
    bpm: f64,
}

impl Tempo {
    pub fn new(low: f32, high: f32) -> Self {
        Self {
            cadence: Cadence::new(),
            low: low.into(),
            range: (high - low).into(),
            ramp: low.into(),
            glide: low.into(),
            bpm: low.into(),
        }
    }
    pub fn tap(&mut self, micros: u64) {
        self.cadence.press(micros);
    }
    pub fn bpm(&self) -> f32 {
        self.bpm as f32
    }
    pub fn step(&mut self, seconds: f32) {
        let dt = f64::from(seconds);
        let (pace, weight) = self.cadence.drive(dt);
        let error = self.low + self.range * pace - self.ramp;
        // Limit travel per beat as well as per second. Easing out of the
        // limiter early rounds the approach even for a very large change.
        let limit = if error > 0. {
            MAX_RISE.min(self.bpm * 0.085)
        } else {
            MAX_FALL.min(self.bpm * 0.065)
        };
        let drive = limit * (error / (limit * 0.98)).tanh();
        // When the next key is late, bleed off the lead that the filters
        // have built up. Otherwise a short burst keeps accelerating for
        // several beats after the hands have stopped.
        let coast = ((self.bpm - self.ramp) / 0.42).clamp(-MAX_FALL, 0.);
        self.ramp += dt * (weight * drive + (1. - weight) * coast);

        // Two cascaded followers keep both tempo and its slope continuous
        // through reversals. Never reset them on a key, rest or deck change.
        let blend = 1. - (-dt / 0.36).exp();
        self.glide += (self.ramp - self.glide) * blend;
        self.bpm += (self.glide - self.bpm) * blend;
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
        assert!(burst.iter().copied().fold(65., f32::max) < 65.6);
    }
    #[test]
    fn sustained_run_eases_into_both_plateaus() {
        let trace = run(25000, |t| t <= 10500 && t % 100 == 0);
        assert_eq!(trace[299], 65.);
        assert!((65.0..65.1).contains(&trace[500]));
        assert!((65.4..66.3).contains(&trace[1000]));
        assert!((69.0..71.).contains(&trace[2000]));
        assert!((87.0..91.).contains(&trace[5000]));
        assert!((108.0..110.).contains(&trace[10000]));
        assert!((trace[11100] - trace[10500]).abs() < 0.2);
        assert!((98.0..102.).contains(&trace[14000]));
        assert!(trace[25000] < 65.1);
        assert!(trace[..10500].windows(2).all(|w| w[1] >= w[0]));
        assert!(trace[12000..].windows(2).all(|w| w[1] <= w[0]));
    }

    #[test]
    fn tempo_and_slope_stay_smooth_during_reversals() {
        let trace = run(24000, |t| {
            t % 70 == 0 && (t < 7400 || (9700..13200).contains(&t))
        });
        let mut previous = 0.;
        for i in (100..trace.len()).step_by(100) {
            let speed = (trace[i] - trace[i - 100]) * 10.;
            assert!((-5.51..=7.51).contains(&speed), "{speed} at {i}");
            // Even a full reversal cannot snap from one rate to the other.
            assert!(
                (speed - previous).abs() < 1.4,
                "{speed} after {previous} at {i}"
            );
            previous = speed;
        }
        assert!(trace[9400] > trace[10700] && trace[12400] > trace[10700]);
        let burst = run(10000, |t| t <= 5500 && t % 100 == 0);
        assert!(burst[6700] - burst[5500] < 6.);
        assert!(burst[7300] < burst[6700]);
    }

    #[test]
    fn word_gaps_do_not_pump_the_tempo() {
        let trace = run(21000, |t| t % 100 == 0 && (t <= 12000 || t % 1200 <= 600));
        for bpm in &trace[12000..] {
            assert!((109.1..109.5).contains(bpm));
        }
    }

    #[test]
    fn adapts_to_a_slower_typist_without_a_sawtooth() {
        let trace = run(18000, |t| {
            (t < 4600 && t % 100 == 0) || (t >= 4600 && t % 400 == 0)
        });
        assert!(trace[4450] > 84. && trace[8000] < 86.);
        assert!(trace[6500..].windows(2).all(|w| w[1] <= w[0]));
        assert!((trace[17000] - 70.).abs() < 0.1);
    }

    #[test]
    fn stray_press_cannot_restart_a_rundown() {
        let quiet = run(8500, |t| t <= 4500 && t % 100 == 0);
        for press in [5200, 5400, 6400] {
            let stray = run(8500, |t| (t <= 4500 && t % 100 == 0) || t == press);
            assert_eq!(stray, quiet);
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
