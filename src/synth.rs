use crate::score::{Note, Sound, Tone};

pub type Stereo = [f32; 2];

// Phase in turns. A corrected parabola avoids a transcendental call on every
// oscillator sample, and its residual harmonics suit these soft waveforms.
#[inline]
pub fn sine(turns: f32) -> f32 {
    let x = turns - (turns + 0.5).floor();
    let y = x * (8. - 16. * x.abs());
    y + 0.225 * (y * y.abs() - y)
}

fn decay(time: f32, rate: f32) -> f32 {
    (-1. / (time * rate)).exp()
}

pub struct Noise(u32);
impl Noise {
    pub fn new(seed: u128) -> Self {
        Self(seed as u32 | 1)
    }
    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x as i32 as f32 / 2147483648.
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    kind: Sound,
    pitch: i32,
    pan: Stereo,
    step: f32,
    phase: f32,
    mod_phase: f32,
    gate: f32,
    amp: f32,
    decay: f32,
    release: f32,
    attack: f32,
    rise: f32,
    bright: f32,
    fade: f32,
    color: f32,
    ratio: f32,
    patch: usize,
    lp: f32,
    hp: f32,
}

impl Voice {
    fn start(n: Note, t: Tone, rate: f32) -> Self {
        use Sound::*;
        // Frequency, attack, body, transient, release, modulator ratio, patch.
        let hz = 440. * 2f32.powf((n.pitch as f32 - 69.) / 12.);
        let (freq, attack, body, transient, release, ratio, patch) = match n.sound {
            Kick => (t.kick, 0.0014, 0.117, 0.022, 0.06, 2., 0),
            Snare => (t.snare, 0.0012, 0.079, 0.039, 0.05, 1.52, 0),
            Rim => (t.snare * 2.21, 0.0009, 0.046, 0.017, 0.04, 1.64, 0),
            Hat => (6900., 0.0012, 0.033, 0.009, 0.015, 1.32, 0),
            Open => (6280., 0.0021, 0.124, 0.042, 0.021, 1.42, 0),
            Shaker => (4400., 0.014, 0.052, 0.020, 0.03, 1.7, 0),
            Bass => (hz, 0.007, 0.57 * t.decay, 0.083, 0.060, 2., 0),
            Pad => (hz, 0.32, 3.4, 0.80, 0.49, 1.005, 0),
            Keys => (
                hz,
                [0.007, 0.010, 0.026, 0.004][t.keyboard],
                [1.22, 0.92, 1.51, 0.57][t.keyboard] * t.decay,
                0.21,
                0.16,
                [2.002, 1.002, 0.997, 2.001][t.keyboard],
                t.keyboard,
            ),
            Lead => (
                hz,
                [0.007, 0.004, 0.075, 0.004, 0.018][t.lead],
                [0.98, 0.62, 1.69, 0.43, 1.04][t.lead] * t.decay,
                0.19,
                0.22,
                [3.993, 2.002, 1.004, 3.006, 1.996][t.lead],
                t.lead,
            ),
        };
        Self {
            kind: n.sound,
            pitch: n.pitch,
            gate: n.gate,
            step: freq / rate,
            amp: n.gain,
            decay: decay(body, rate),
            bright: 1.,
            fade: decay(transient, rate),
            release: decay(release, rate),
            rise: 1. / (rate * attack),
            ratio,
            patch,
            pan: [(1. - n.pan).sqrt(), (1. + n.pan).sqrt()],
            color: t.color,
            ..Self::default()
        }
    }

    #[inline]
    fn sample(&mut self, noise: f32, wow: f32, db: f32) -> f32 {
        use Sound::*;
        let b = self.bright;
        self.bright *= self.fade;
        self.attack = (self.attack + self.rise).min(1.);
        self.gate -= db;
        self.amp *= if self.gate <= 0. {
            self.release
        } else {
            self.decay
        };
        let speed = match self.kind {
            Kick => 1. + b * (1.28 + 1.62 * b),
            Snare | Rim => 1. + 0.32 * b,
            Bass => 1. + 0.026 * b,
            _ => wow,
        };
        self.phase += self.step * speed;
        self.mod_phase += self.step * self.ratio * speed;
        if self.phase >= 1. {
            self.phase -= 1.;
        }
        if self.mod_phase >= 1. {
            self.mod_phase -= 1.;
        }
        let p = self.phase;
        let m = sine(self.mod_phase);
        let c = self.color;
        let v = match self.kind {
            Kick => sine(p) + 0.16 * b * m + 0.09 * b * b * noise,
            Snare | Rim => {
                self.lp += 0.52 * (noise - self.lp);
                self.hp += 0.11 * (self.lp - self.hp);
                if self.kind == Rim {
                    0.53 * sine(p) + 0.30 * m + 0.36 * (self.lp - self.hp)
                } else {
                    (sine(p) * 0.58 + 0.26 * m) * b + (self.lp - self.hp) * 1.48
                }
            }
            Hat | Open | Shaker => {
                self.lp += 0.54 * (noise - self.lp);
                let air = noise - self.lp;
                1.51 * air + 0.19 * sine(p) * m
            }
            Bass => 0.86 * sine(p + (0.016 + 0.029 * b) * m) + 0.17 * m + 0.083 * b * sine(3. * p),
            Pad => 0.53 * sine(p) + 0.47 * m + 0.14 * sine(2. * p) + 0.061 * sine(3. * p),
            Keys => match self.patch {
                0 => sine(p + (0.023 + 0.125 * b) * m * c) + 0.10 * m,
                1 => 0.66 * sine(p) + 0.31 * m + 0.31 * c * sine(p * 2.) + b * 0.134 * sine(p * 3.),
                2 => 0.57 * sine(p + 0.044 * sine(p * 2.)) + 0.41 * m + 0.21 * c * sine(3. * p),
                _ => {
                    sine(p + 0.063 * c * m * b)
                        + 0.29 * m
                        + 0.155 * b * sine(3. * p)
                        + 0.037 * noise * b * b
                }
            },
            Lead => match self.patch {
                0 => sine(p + 0.081 * c * b * m) + 0.16 * b * m,
                1 => sine(p + 0.11 * c * b * m) + 0.20 * m + 0.07 * sine(3. * p),
                2 => 0.55 * sine(p) + 0.42 * m + 0.21 * c * sine(p * 2.),
                3 => sine(p + 0.071 * b * m) + 0.27 * b * m + 0.17 * c * sine(2. * p),
                _ => sine(p + 0.068 * m * c) + 0.11 * sine(2. * p),
            },
        };
        v * self.amp * self.attack
    }
}

// Keep bass/kick, backbeat, top percussion and harmony on independent faders.
#[derive(Default)]
pub struct Buses {
    pub low: Stereo,
    pub back: Stereo,
    pub high: Stereo,
    pub music: Stereo,
}

pub struct Synth {
    voices: [Voice; 40],
    len: usize,
    noise: Noise,
    rate: f32,
    duck: f32,
    recovery: f32,
    choke: f32,
    slow: f32,
    fast: f32,
}

impl Synth {
    pub fn new(rate: f32, seed: u128) -> Self {
        Self {
            voices: [Voice::default(); 40],
            len: 0,
            noise: Noise::new(seed),
            rate,
            duck: 0.,
            recovery: decay(0.144, rate),
            choke: decay(0.014, rate),
            slow: 0.,
            fast: 0.,
        }
    }

    pub fn note(&mut self, n: Note, t: Tone) {
        use Sound::*;
        if n.sound == Kick {
            self.duck = 1.;
        }
        for v in &mut self.voices[..self.len] {
            if (v.kind == Bass && n.sound == Bass)
                || (v.kind == Open && n.sound == Hat)
                || (v.kind == n.sound && v.pitch == n.pitch && matches!(n.sound, Lead | Keys))
            {
                v.gate = 0.;
                v.release = self.choke;
            }
        }
        let i = if self.len < self.voices.len() {
            self.len += 1;
            self.len - 1
        } else {
            (0..self.len)
                .min_by(|&i, &j| self.voices[i].amp.total_cmp(&self.voices[j].amp))
                .unwrap()
        };
        self.voices[i] = Voice::start(n, t, self.rate);
    }

    pub fn sample(&mut self, db: f32, drift: f32) -> Buses {
        use Sound::*;
        self.duck *= self.recovery;
        self.slow = (self.slow + 0.38 / self.rate).fract();
        self.fast = (self.fast + 5.33 / self.rate).fract();
        let wow = 1. + drift * (sine(self.slow) + 0.24 * sine(self.fast));
        let mut out = Buses::default();
        let mut i = 0;
        while i < self.len {
            let v = &mut self.voices[i];
            let s = v.sample(self.noise.next(), wow, db);
            let (bus, gain) = match v.kind {
                Kick => (&mut out.low, 1.),
                Bass => (&mut out.low, 1. - self.duck * 0.52),
                Rim | Snare => (&mut out.back, 1.),
                Hat | Open | Shaker => (&mut out.high, 1.),
                _ => (&mut out.music, 1. - self.duck * 0.24),
            };
            for (sample, pan) in bus.iter_mut().zip(v.pan) {
                *sample += s * pan * gain;
            }
            if v.amp < 0.000015 {
                self.len -= 1;
                self.voices[i] = self.voices[self.len];
            } else {
                i += 1;
            }
        }
        out
    }
}
