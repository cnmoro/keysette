//! The drummer, bassist and keyboardist share a two-bar pattern. Small
//! performance deviations vary per pass, while the strong accents stay put.
use super::{Bar, Note, Sound, harmony::Chord};
use crate::random::{Rng, Seed};
type Steps = &'static [usize];

struct Pattern {
    kick: [Steps; 2],
    back: Steps,
    keys: [Steps; 2],
    bass: [Steps; 2],
}
const POCKETS: [Pattern; 6] = [
    Pattern {
        kick: [&[0, 6, 10], &[0, 7, 10, 15]],
        back: &[4, 12],
        keys: [&[0, 7], &[0, 10]],
        bass: [&[0, 10], &[0, 7, 14]],
    },
    Pattern {
        kick: [&[0, 3, 9], &[0, 6, 9, 14]],
        back: &[4, 12],
        keys: [&[0, 6, 11], &[0, 6]],
        bass: [&[0, 9], &[0, 6, 14]],
    },
    Pattern {
        kick: [&[0, 7, 10], &[0, 3, 10]],
        back: &[4, 12],
        keys: [&[0, 10], &[0, 7, 13]],
        bass: [&[0, 7], &[0, 10, 13]],
    },
    Pattern {
        kick: [&[0, 6, 11], &[0, 5, 12]],
        back: &[8],
        keys: [&[0, 7, 12], &[0, 5, 11]],
        bass: [&[0, 6, 11], &[0, 10]],
    },
    Pattern {
        kick: [&[0, 8, 11], &[0, 6, 8]],
        back: &[4, 12],
        keys: [&[0, 5, 11], &[0, 6, 12]],
        bass: [&[0, 8], &[0, 6, 12]],
    },
    Pattern {
        kick: [&[0, 5, 10], &[0, 7, 9, 14]],
        back: &[4, 12],
        keys: [&[0, 6], &[0, 9]],
        bass: [&[0, 5, 10], &[0, 9]],
    },
];

pub(super) struct Band {
    pocket: &'static Pattern,
    pub swing: [f32; 4],
    touch: usize,
    behind: f32,
    hat: usize,
    rim: bool,
    broken: bool,
    arp: [usize; 5],
}

pub(super) struct Part {
    pub chord: Chord,
    pub next: Chord,
    pub bar: u64,
    pub quiet: bool,
    pub lift: bool,
    pub ending: bool,
}

impl Band {
    pub fn new(seed: Seed) -> Self {
        let mut r = seed.stream(22, 0);
        let mut feel = seed.stream(27, 0);
        let eighth = feel.between(0.006, 0.087);
        let sixteenth = feel.between(0.015, 0.055) + eighth * 0.5;
        Self {
            pocket: &POCKETS[r.index(POCKETS.len())],
            swing: [0., sixteenth, eighth, sixteenth],
            touch: feel.index(4),
            behind: r.between(0.019, 0.049),
            hat: r.index(4),
            rim: r.chance(0.46),
            broken: r.chance(0.32),
            arp: r.pick(&[
                [0, 2, 1, 3, 2],
                [1, 2, 3, 1, 0],
                [0, 1, 3, 2, 1],
                [0, 3, 1, 2, 3],
            ]),
        }
    }

    pub fn play(&self, p: &Part, seed: Seed, out: &mut Bar) {
        self.comp(p, &mut seed.stream(23, p.bar), out);
        if !p.quiet {
            self.bass(p, &mut seed.stream(24, p.bar), out);
        }
        self.beat(p, &mut seed.stream(25, p.bar), out);
    }

    fn comp(&self, p: &Part, r: &mut Rng, out: &mut Bar) {
        let keys = self.pocket.keys[p.bar as usize % 2];
        let notes = p.chord.notes;
        let broken = self.broken ^ (p.bar / 8 % 6 == 3);
        // Distinct comping styles. Keep the downbeats of a handover intact.
        let offbeat = self.touch == 1 && p.bar % 2 == 1 && !p.ending;
        let rolled = self.touch == 2 && !p.ending;
        let short = self.touch == 3 && !p.quiet && !p.ending;
        let strum = if rolled {
            r.between(0.042, 0.063)
        } else {
            r.between(0.009, 0.024)
        };
        for (i, &pitch) in notes.iter().enumerate() {
            let gate = if p.ending {
                3.32
            } else if short {
                0.79
            } else if broken {
                1.08
            } else if p.quiet {
                3.5
            } else {
                keys[1] as f32 * 0.235
            };
            out.put(
                if offbeat && i > 0 { 2 } else { 0 },
                strum * i as f32,
                Note {
                    pitch,
                    sound: Sound::Keys,
                    gain: [0.155, 0.176, 0.164, 0.205][i] * r.between(0.90, 1.07),
                    gate,
                    pan: (i as f32 - 1.5) * 0.19 - 0.08,
                    ..Note::default()
                },
            );
            if (p.lift || p.quiet) && i > 0 && !p.ending {
                out.put(
                    0,
                    0.08,
                    Note {
                        sound: Sound::Pad,
                        pitch,
                        gain: 0.020,
                        gate: 3.18,
                        pan: (i as f32 - 2.) * 0.48,
                        ..Note::default()
                    },
                );
            }
        }
        if p.ending {
            return;
        }
        if broken {
            let rhythm = if p.bar.is_multiple_of(2) {
                [4, 6, 9, 12, 14]
            } else {
                [3, 6, 8, 11, 14]
            };
            for (j, &tick) in rhythm.iter().enumerate() {
                if p.quiet && tick > 9 || j == 4 && !p.lift {
                    break;
                }
                let k = self.arp[j];
                out.put(
                    tick,
                    r.between(0.003, 0.023),
                    Note {
                        sound: Sound::Keys,
                        pitch: notes[k],
                        gain: r.between(0.127, 0.206),
                        gate: 1.18,
                        pan: (k as f32 - 1.5) * 0.17,
                        ..Note::default()
                    },
                );
            }
        } else if !p.quiet {
            for (idx, &tick) in keys.iter().enumerate().skip(1) {
                if idx > 1 && (!p.lift && p.bar % 4 != 2) {
                    continue;
                }
                let gate = if idx == 1 { 1.03 } else { 0.46 };
                for j in (idx - 1)..3 {
                    let k = j + 1;
                    out.put(
                        tick,
                        0.012 + j as f32 * 0.009,
                        Note {
                            pitch: notes[k],
                            sound: Sound::Keys,
                            gain: r.between(0.083, 0.132),
                            gate,
                            pan: (k as f32 - 1.5) * 0.19 - 0.08,
                            ..Note::default()
                        },
                    );
                }
            }
        }
    }

    fn bass(&self, p: &Part, r: &mut Rng, out: &mut Bar) {
        let steps = self.pocket.bass[p.bar as usize % 2];
        let root = p.chord.bass;
        for (i, &t) in steps.iter().enumerate() {
            if p.ending && t >= 10 {
                break;
            }
            let next = steps.get(i + 1).copied().unwrap_or(16);
            let pitch = if t >= 13 {
                // Short chromatic pickup into the next root.
                p.next.bass + if root > p.next.bass { 1 } else { -1 }
            } else if i == 0 || (p.bar + i as u64).is_multiple_of(3) {
                root
            } else {
                let fifth = if p.chord.contains(root + 7) { 7 } else { 6 };
                if root > 40 {
                    root + fifth - 12
                } else {
                    root + fifth
                }
            };
            out.put(
                t,
                0.020,
                Note {
                    sound: Sound::Bass,
                    pitch,
                    gain: if i == 0 { 0.187 } else { 0.147 },
                    pan: 0.,
                    gate: (next - t) as f32 * r.between(0.185, 0.233),
                    ..Note::default()
                },
            );
        }
    }

    fn beat(&self, p: &Part, r: &mut Rng, out: &mut Bar) {
        use Sound::*;
        let fill = p.bar % 8 == 7 || p.ending;
        if !p.quiet {
            for &t in self.pocket.kick[p.bar as usize % 2] {
                if fill && t >= 11 || t > 0 && t % 4 != 0 && r.chance(0.075) {
                    continue;
                }
                out.drum(
                    t,
                    0.,
                    Kick,
                    if t == 0 { 0.57 } else { r.between(0.39, 0.48) },
                    0.,
                );
            }
            for &t in self.pocket.back {
                let rim = self.rim && !p.lift;
                out.drum(
                    t,
                    self.behind + r.between(-0.004, 0.006),
                    if rim { Rim } else { Snare },
                    if rim { 0.235 } else { 0.38 },
                    0.04,
                );
            }
            if fill {
                for &t in r.pick::<Steps>(&[&[10, 14, 15], &[11, 14], &[14, 15], &[10, 11, 15]]) {
                    out.drum(t, self.behind, Rim, r.between(0.094, 0.165), -0.18);
                }
            } else if r.chance(0.4) {
                out.drum(r.pick(&[3, 7, 11, 15]), 0.014, Snare, 0.085, -0.10);
            }
        }
        let grid: Steps = match self.hat {
            0 => &[0, 2, 4, 6, 8, 10, 12, 14],
            1 => &[0, 2, 5, 6, 8, 10, 13, 14],
            2 => &[0, 3, 4, 6, 8, 11, 12, 14],
            _ => &[0, 2, 4, 6, 7, 8, 10, 12, 14, 15],
        };
        for &t in grid {
            if (p.quiet && t % 4 != 2) || (fill && t > 12) {
                continue;
            }
            let (sound, gain) = if t == 14 && p.bar % 2 == 1 && !p.quiet && r.chance(0.52) {
                (Open, 0.058)
            } else if p.lift && t % 4 == 0 {
                (Ride, 0.123)
            } else if t % 4 == 2 {
                (Hat, 0.161)
            } else if t % 2 == 1 {
                (Hat, 0.076)
            } else {
                (Hat, 0.096)
            };
            out.drum(
                t,
                r.between(0.0, 0.013),
                sound,
                gain * r.between(0.82, 1.10),
                -0.26,
            );
        }
        if p.lift {
            for t in [3, 7, 11, 15] {
                out.drum(t, 0.012, Shaker, 0.072, 0.32);
            }
        }
    }
}
