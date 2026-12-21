//! The input side needs only the time of a fresh key-down. The audio side
//! advances continuously, including during silence, on the audio sample clock.

pub struct Tempo {
    low: f32,
    high: f32,
    bpm: f32,
    age: f32,
    period: f32,
    last: Option<u64>,
    gaps: [f32; 3],
    count: usize,
}

impl Tempo {
    pub fn new(low: f32, high: f32) -> Self {
        Self {
            low,
            high,
            bpm: low,
            age: 10.,
            period: 0.5,
            last: None,
            gaps: [0.5; 3],
            count: 0,
        }
    }

    pub fn tap(&mut self, micros: u64) {
        let gap = self
            .last
            .map_or(2., |prev| micros.saturating_sub(prev) as f32 * 1e-6);
        if gap < 0.028 {
            return;
        } // near-simultaneous chord
        self.last = Some(micros);
        self.age = 0.;
        if gap > 1.05 {
            // Give the first press a small response without assuming a fast burst.
            self.period = 0.49;
            self.count = 0;
            return;
        }

        let x = gap.clamp(0.060, 0.8);
        self.gaps[self.count % 3] = x;
        self.count += 1;
        let [a, b, c] = self.gaps;
        let median = a.min(b).max(a.max(b).min(c));
        // Catch sustained changes in two intervals. An isolated fast pair
        // has little influence once a cadence is established.
        let observed = match self.count {
            1 => x.max(0.145),
            2 => (a + b) * 0.5,
            _ => 0.62 * median + 0.38 * x,
        };
        if x > self.period * 2.5 && x > 0.32 {
            // A late stroke is evidence for the slowdown already heard in the gap.
            // Do not rebound to the old median on the next key.
            self.period = x;
            self.gaps.fill(x);
            return;
        }
        let gain = if self.count < 3 {
            1.
        } else if (observed - self.period).abs() > self.period * 0.19 {
            0.79
        } else {
            0.34
        };
        self.period += gain * (observed - self.period);
    }

    pub fn bpm(&self) -> f32 {
        self.bpm
    }

    pub fn step(&mut self, dt: f32) {
        self.age = (self.age + dt).min(10.);
        // Wait for an expected next stroke, with more grace for a slow typist.
        let late = (self.age - (self.period * 1.52 + 0.045).clamp(0.19, 0.86)).max(0.);
        let confidence = (-late / 0.39).exp();
        let pace = ((self.period.recip() - 0.85) / 10.7).clamp(0., 1.);
        let target = self.low + (self.high - self.low) * pace.powf(0.76) * confidence;
        let delta = target - self.bpm;
        // Adaptive bandwidth: settle small fluctuations gently, open up on
        // a change of pace. Smooth in seconds, independent of buffer size.
        let tau = if delta > 0. { 0.060 } else { 0.135 } + 0.18 / (1. + delta.abs() * 0.22);
        self.bpm += delta * (1. - (-dt / tau).exp());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_curve() {
        let mut clock = Tempo::new(64., 118.);
        let mut trace = Vec::new();
        for t in 0..=7000 {
            if (t < 2000 && t % 400 == 0)
                || ((2000..=4000).contains(&t) && t % 100 == 0)
                || (t > 4000 && t <= 5500 && t % 500 == 0)
            {
                clock.tap(t * 1000);
            }
            clock.step(0.001);
            if t % 250 == 0 {
                trace.push(clock.bpm());
            }
        }
        println!("BPM every 250 ms: {trace:.1?}");
        assert!(trace[7] > 73. && trace[7] < 80.);
        assert!(trace[10] > 102.);
        assert!(trace[16] > 109.);
        assert!(trace[19] < 88.);
        assert!((trace[28] - 64.).abs() < 4.);
    }

    #[test]
    fn silence_and_bursts() {
        let mut c = Tempo::new(62., 120.);
        for t in 0..=5000 {
            if t <= 2000 && (t % 100 == 0 || t % 100 == 6) {
                c.tap(t * 1000);
            }
            c.step(0.001);
            assert!((62.0..=120.).contains(&c.bpm()));
            if t == 2000 {
                assert!(c.bpm() > 110. && c.bpm() < 118.);
            }
            if t == 3000 {
                assert!(c.bpm() < 78.);
            }
        }
        assert!(c.bpm() < 62.2);
    }
}
