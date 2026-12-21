use crate::bank::Bank;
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
    pos: f32,
    body_phase: f32,
    sample: usize,
    gate: f32,
    amp: f32,
    decay: f32,
    release: f32,
    attack: f32,
    rise: f32,
    transient: f32,
    fade: f32,
    lp: f32,
    cutoff: f32,
    sub_step: f32,
}

impl Voice {
    fn start(n: Note, t: Tone, rate: f32, bank: &Bank, alt: usize) -> Self {
        use Sound::*;
        let (sample, step) = match n.sound {
            Pad | Bass => (0, 440. * 2f32.powf((n.pitch as f32 - 69.) / 12.) / rate),
            _ => bank.select(n.sound, n.pitch, t, alt, rate),
        };
        // Body and release use beats for pitched parts, seconds for drums.
        // Keep the physical attacks in seconds except for the pad swell.
        let (attack, body, release, cutoff) = match n.sound {
            Kick => (0.0015, 0.21, 0.032, 1850.),
            Snare => (0.001, 0.28, 0.048, 4600.),
            Rim => (0.001, 0.18, 0.04, 3900.),
            Hat | Shaker => (0.0009, 0.094, 0.026, 7100.),
            Open | Ride => (0.001, 0.54, 0.096, 6300.),
            Bass => (0.012, 1.20, 0.10, 580.),
            Pad => (0.40, 5.0, 0.52, 1650.),
            Keys => (0.004, 6.0, 0.28, 2200. + n.gain * 3850.),
            Lead => (0.003, 5.3, 0.35, 3100. + n.gain * 2200.),
            Echo => (0.010, 1.3, 0.17, 1500.),
        };
        Self {
            kind: n.sound,
            pitch: n.pitch,
            pan: [(1. - n.pan).sqrt(), (1. + n.pan).sqrt()],
            step,
            sample,
            sub_step: 50. / rate,
            gate: n.gate,
            amp: if n.sound == Echo {
                n.gain * t.space
            } else {
                n.gain
            },
            decay: 1. / body,
            release: 1. / release,
            rise: 1. / attack,
            transient: 1.,
            fade: decay(0.065, rate),
            cutoff: 1. - (-std::f32::consts::TAU * cutoff * t.color / rate).exp(),
            ..Self::default()
        }
    }

    #[inline]
    fn sample(&mut self, bank: &Bank, wow: f32, db: f32, dt: f32) -> f32 {
        use Sound::*;
        let step = match self.kind {
            Bass | Pad | Keys | Lead | Echo => db,
            _ => dt,
        };
        let attack_step = if self.kind == Pad { db } else { dt };
        self.attack = (self.attack + self.rise * attack_step).min(1.);
        self.gate -= db;
        let loss = if self.gate <= 0. {
            self.release
        } else {
            self.decay
        };
        self.amp -= self.amp * loss * step;
        self.transient *= self.fade;
        let b = self.transient;
        let x = match self.kind {
            Bass => {
                self.pos = (self.pos + self.step * (1. + 0.012 * b)).fract();
                let p = self.pos;
                0.79 * sine(p)
                    + 0.235 * sine(p * 2.)
                    + 0.115 * (0.43 + b) * sine(3. * p)
                    + 0.058 * b * sine(5. * p)
            }
            Pad => {
                self.pos = (self.pos + self.step * wow).fract();
                self.body_phase = (self.body_phase + self.step * wow * 0.995).fract();
                0.52 * sine(self.pos) + 0.48 * sine(self.body_phase) + 0.12 * sine(2. * self.pos)
            }
            _ => {
                let Some(raw) = bank.read(self.sample, self.pos) else {
                    self.amp = 0.;
                    return 0.;
                };
                self.pos += self.step
                    * if matches!(self.kind, Keys | Lead | Echo) {
                        wow
                    } else {
                        1.
                    };
                if self.kind == Kick {
                    self.body_phase =
                        (self.body_phase + self.sub_step * (1. + 0.93 * b * b * b)).fract();
                    raw * 0.73 + 0.53 * b.sqrt() * sine(self.body_phase)
                } else {
                    raw
                }
            }
        };
        self.lp += self.cutoff * (x - self.lp);
        self.lp * self.amp * self.attack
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
    variants: Noise,
    rate: f32,
    duck: f32,
    trigger: f32,
    attack: f32,
    slow: f32,
    fast: f32,
}

impl Synth {
    pub fn new(rate: f32, seed: u128) -> Self {
        Self {
            voices: [Voice::default(); 40],
            len: 0,
            variants: Noise::new(seed),
            rate,
            duck: 0.,
            trigger: 0.,
            attack: 1. - decay(0.004, rate),
            slow: 0.,
            fast: 0.,
        }
    }

    pub fn note(&mut self, mut n: Note, t: Tone, bank: &Bank, db: f32) {
        use Sound::*;
        // Ease the rhythm section forward and shorten comping as the
        // groove picks up. Keep the same pattern and the same melody.
        let energy = ((db * self.rate * 60. - 64.) / 54.).clamp(0., 1.);
        match n.sound {
            Hat | Shaker | Open | Ride => n.gain *= 0.86 + 0.30 * energy,
            Snare | Rim => n.gain *= 0.95 + 0.12 * energy,
            Keys => n.gate *= 1.04 - 0.16 * energy,
            _ => {}
        }
        if n.sound == Kick {
            self.trigger = 1.;
        }
        for v in &mut self.voices[..self.len] {
            if (v.kind == Bass && n.sound == Bass)
                || (v.kind == Open && n.sound == Hat)
                || (v.kind == n.sound && v.pitch == n.pitch && matches!(n.sound, Lead | Keys))
            {
                v.gate = 0.;
                v.release = if v.kind == Open {
                    1. / 0.014
                } else {
                    1. / 0.018
                };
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
        // Repeats must not alter the choice of the next drum sample.
        let alt = n.sound != Echo && self.variants.next() > 0.;
        self.voices[i] = Voice::start(n, t, self.rate, bank, alt as usize);
    }

    pub fn sample(&mut self, db: f32, drift: f32, bank: &Bank) -> Buses {
        use Sound::*;
        // A quarter-beat recovery keeps the bass swell behind the kick.
        self.trigger -= self.trigger * db / 0.25;
        self.duck += self.attack * (self.trigger - self.duck);
        self.slow = (self.slow + 0.38 / self.rate).fract();
        self.fast = (self.fast + 5.33 / self.rate).fract();
        let wow = 1. + drift * (sine(self.slow) + 0.24 * sine(self.fast));
        let mut out = Buses::default();
        let mut i = 0;
        while i < self.len {
            let v = &mut self.voices[i];
            let s = v.sample(bank, wow, db, 1. / self.rate);
            let (bus, gain) = match v.kind {
                Kick => (&mut out.low, 1.),
                Bass => (&mut out.low, 1. - self.duck * 0.39),
                Rim | Snare => (&mut out.back, 1.),
                Hat | Open | Shaker | Ride => (&mut out.high, 1.),
                _ => (&mut out.music, 1. - self.duck * 0.17),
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

#[test]
fn note_tails_follow_beats_while_pitch_follows_sample_time() {
    use crate::{random::Seed, score::Score};
    use Sound::*;
    let bank = Bank::new();
    let tone = Score::new(Seed(1)).tone;
    let rate = 24000.;
    for sound in [Bass, Pad, Keys, Lead, Echo] {
        let n = Note {
            sound,
            pitch: 65,
            gain: 0.5,
            gate: 0.125,
            ..Note::default()
        };
        let mut slow = Voice::start(n, tone, rate, &bank, 0);
        let mut fast = slow;
        // A quarter of a beat takes 6000 frames at 60 BPM and 3000 at 120.
        for _ in 0..3000 {
            slow.sample(&bank, 1., 1. / rate, 1. / rate);
            fast.sample(&bank, 1., 2. / rate, 1. / rate);
        }
        assert_eq!(slow.pos, fast.pos, "{sound:?} changed pitch");
        for _ in 0..3000 {
            slow.sample(&bank, 1., 1. / rate, 1. / rate);
        }
        assert!(fast.amp > 0.);
        assert!((slow.amp - fast.amp).abs() < 0.001, "{sound:?} release");
        assert!((slow.attack - fast.attack).abs() < 0.001, "{sound:?} swell");
    }
}
