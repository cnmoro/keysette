//! Bar planner. All note positions and gates are expressed in quarter notes.
//! A fixed-capacity event list keeps the audio thread allocation free.
use crate::random::{Rng, Seed};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sound {
    #[default]
    Kick,
    Snare,
    Rim,
    Hat,
    Open,
    Shaker,
    Bass,
    Keys,
    Pad,
    Lead,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Note {
    pub beat: f32,
    pub sound: Sound,
    pub pitch: i32,
    pub gain: f32,
    pub gate: f32,
    pub pan: f32,
}

pub struct Bar {
    notes: [Note; 96],
    len: usize,
    cursor: usize,
    swing: f32,
}

impl Bar {
    pub fn new() -> Self {
        Self {
            notes: [Note::default(); 96],
            len: 0,
            cursor: 0,
            swing: 0.,
        }
    }
    fn put(&mut self, tick: usize, offset: f32, mut n: Note) {
        n.beat = (tick as f32 * 0.25 + if tick % 2 == 1 { self.swing } else { 0. } + offset)
            .clamp(0., 3.994);
        self.notes[self.len] = n;
        self.len += 1;
    }
    fn drum(&mut self, tick: usize, delay: f32, sound: Sound, gain: f32, pan: f32) {
        self.put(
            tick,
            delay,
            Note {
                sound,
                gain,
                pan,
                gate: 2.,
                ..Note::default()
            },
        );
    }
    pub fn pop(&mut self, beat: f32) -> Option<Note> {
        if self.cursor >= self.len || self.notes[self.cursor].beat > beat {
            return None;
        }
        self.cursor += 1;
        Some(self.notes[self.cursor - 1])
    }
}

const SCALE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const NAMES: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

// Four different tonal centers in the same parent pitch collection. Degrees
// are zero-based here. Pick a route, then vary the cadence and harmonic rhythm.
const ROUTES: [[[i32; 4]; 4]; 4] = [
    [[0, 5, 1, 4], [0, 2, 3, 1], [3, 4, 2, 5], [0, 3, 5, 4]],
    [[5, 3, 0, 4], [5, 1, 2, 5], [5, 4, 3, 2], [5, 2, 3, 1]],
    [[1, 4, 1, 0], [1, 2, 3, 4], [1, 0, 4, 1], [1, 3, 5, 4]],
    [[4, 3, 0, 4], [4, 5, 3, 0], [4, 1, 3, 4], [4, 0, 3, 1]],
];

#[derive(Clone, Copy)]
struct Groove {
    // Sixteenth-note positions. Ghost notes and turnarounds are generated.
    kick: &'static [usize],
    snare: &'static [usize],
    comp: &'static [usize],
    bass: &'static [usize],
}
const GROOVES: [Groove; 6] = [
    Groove {
        kick: &[0, 6, 10],
        snare: &[4, 12],
        comp: &[0, 7, 10],
        bass: &[0, 6, 10, 14],
    },
    Groove {
        kick: &[0, 3, 9, 14],
        snare: &[4, 12],
        comp: &[0, 6, 13],
        bass: &[0, 3, 9],
    },
    Groove {
        kick: &[0, 7, 10, 15],
        snare: &[4, 12],
        comp: &[0, 10],
        bass: &[0, 7, 12],
    },
    Groove {
        kick: &[0, 6, 11],
        snare: &[8],
        comp: &[0, 3, 9, 14],
        bass: &[0, 6, 11],
    },
    Groove {
        kick: &[0, 4, 8, 12],
        snare: &[4, 12],
        comp: &[2, 6, 10, 14],
        bass: &[0, 7, 10, 14],
    },
    Groove {
        kick: &[0, 5, 8, 11],
        snare: &[4, 12],
        comp: &[0, 5, 11],
        bass: &[0, 5, 8, 11],
    },
];

#[derive(Clone, Copy)]
pub struct Tone {
    pub keyboard: usize,
    pub lead: usize,
    pub color: f32,
    pub kick: f32,
    pub snare: f32,
    pub decay: f32,
    pub drift: f32,
    pub space: f32,
}

pub struct Score {
    pub seed: Seed,
    pub tone: Tone,
    mode: usize,
    groove: usize,
    route: [usize; 2],
    swing: f32,
    hat_pulses: usize,
    broken: bool,
    double: bool,
    prev: [i32; 4],
}

impl Score {
    pub fn new(seed: Seed) -> Self {
        let mut r = seed.stream(0, 0);
        let mode = r.index(4);
        let groove = r.index(GROOVES.len());
        let tone = Tone {
            keyboard: r.index(4),
            lead: r.index(5),
            color: r.between(0.45, 1.12),
            kick: r.between(45., 62.),
            snare: r.between(149., 221.),
            decay: r.between(0.82, 1.38),
            drift: r.between(0.0009, 0.0036),
            space: r.between(0.14, 0.32),
        };
        let a = r.index(4);
        Self {
            seed,
            tone,
            mode,
            groove,
            route: [a, (a + 1 + r.index(3)) % 4],
            swing: if groove == 4 {
                r.between(0.01, 0.046)
            } else {
                r.between(0.025, 0.096)
            },
            hat_pulses: r.pick(&[5, 7, 8, 8, 9, 11, 13, 16]),
            broken: r.chance(0.31),
            double: r.chance(0.36),
            prev: [52, 56, 60, 65],
        }
    }

    pub fn label(&self) -> (&'static str, &'static str, &'static str) {
        let center = [0, 9, 2, 7][self.mode];
        (
            NAMES[((self.seed.pitch_set() + center) % 12) as usize],
            ["major", "minor", "Dorian", "Mixolydian"][self.mode],
            ["Tines", "Felt", "Reeds", "Nylon"][self.tone.keyboard],
        )
    }

    fn pitch(&self, degree: i32) -> i32 {
        48 + self.seed.pitch_set()
            + 12 * degree.div_euclid(7)
            + SCALE[degree.rem_euclid(7) as usize]
    }
    fn degree(&self, bar: u64, half: usize) -> i32 {
        let section = bar / 8;
        let bridge = matches!(section % 6, 2 | 4);
        let route = self.route[bridge as usize];
        let pos = (bar % 4) as usize;
        let mut r = self.seed.stream(1, bar / 4);
        let mut degrees = ROUTES[self.mode][route];
        if bar >= 8 && r.chance(0.46) {
            let alt = ROUTES[self.mode][r.index(4)];
            degrees[1] = alt[1];
            degrees[2] = alt[2];
        }
        if half == 1 && (self.double || pos == 3) {
            let next = degrees[(pos + 1) % 4];
            // A diatonic approach by fifth, with a substitute for diminished vii.
            let approach = (next + 4) % 7;
            if approach != 6 && approach != degrees[pos] {
                return approach;
            }
            return degrees[(pos + 2) % 4];
        }
        degrees[pos]
    }

    fn voice(&mut self, degree: i32, r: &mut Rng) -> [i32; 4] {
        let extension = if degree != 2 && r.chance(0.49) { 8 } else { 0 };
        let degrees = if extension == 8 {
            [2, 4, 6, 8]
        } else {
            [0, 2, 4, 6]
        };
        let mut best = [0; 4];
        let mut score = i32::MAX;
        // Search inversions and octaves, penalizing register drift and leaps.
        for inversion in 0..4 {
            for octave in -2..=1 {
                let mut chord = [0; 4];
                let mut cost = 0;
                for (i, item) in chord.iter_mut().enumerate() {
                    let j = i + inversion;
                    let n = self.pitch(degree + degrees[j % 4]) + 12 * (octave + (j / 4) as i32);
                    *item = n;
                    cost += (n - self.prev[i]).abs() * 3 + (n - (52 + i as i32 * 4)).abs();
                    if !(48..=73).contains(&n) {
                        cost += 40;
                    }
                }
                if cost < score {
                    score = cost;
                    best = chord;
                }
            }
        }
        self.prev = best;
        best
    }

    pub fn plan(&mut self, bar: u64, ending: bool, out: &mut Bar) {
        out.len = 0;
        out.cursor = 0;
        out.swing = self.swing;
        let section = (bar / 8) % 6;
        let pos = bar % 8;
        let sparse = (section == 3 && pos < 4) || (section == 5 && pos >= 6);
        let lift = section == 2 || section == 4;
        let fill = ending || pos == 7;
        let g = GROOVES[self.groove];
        let mut r = self.seed.stream(2, bar);
        let half_change = (self.double && bar % 2 == 1) || bar % 4 == 3;
        let root = self.degree(bar, 0);
        let other = if half_change {
            self.degree(bar, 1)
        } else {
            root
        };
        let chord = self.voice(root, &mut r);
        let next = if half_change {
            self.voice(other, &mut r)
        } else {
            chord
        };
        let arp = self.broken ^ (section == 4);
        for (i, &notes) in [chord, next].iter().enumerate() {
            if i == 1 && !half_change {
                break;
            }
            let start = i * 8;
            let end = if half_change { start + 8 } else { 16 };
            if !ending && (sparse || lift || (pos < 2 && !arp)) {
                for j in [0, 2, 3] {
                    out.put(
                        start,
                        0.,
                        Note {
                            sound: Sound::Pad,
                            pitch: notes[j],
                            gain: 0.036,
                            gate: (end - start) as f32 * 0.24,
                            pan: [-0.55, 0., 0.49, 0.17][j],
                            ..Note::default()
                        },
                    );
                }
            }
            for tick in start..end {
                if (ending || fill) && tick >= 12 {
                    break;
                }
                if arp {
                    if tick % 2 == 1 || (tick != start && r.chance(0.17)) {
                        continue;
                    }
                    let k = [0, 2, 1, 3, 2, 1, 3, 1][tick / 2];
                    out.put(
                        tick,
                        r.between(0., 0.013),
                        Note {
                            sound: Sound::Keys,
                            pitch: notes[k],
                            gain: r.between(0.105, 0.16),
                            gate: 1.12,
                            pan: (k as f32 - 1.6) * 0.23,
                            ..Note::default()
                        },
                    );
                } else if tick == start || (!sparse && g.comp.contains(&tick) && r.chance(0.82)) {
                    let vel = if tick == start {
                        0.094
                    } else {
                        r.between(0.052, 0.077)
                    };
                    let until = g
                        .comp
                        .iter()
                        .copied()
                        .find(|&t| t > tick && t < end)
                        .unwrap_or(end);
                    let length =
                        (until - tick) as f32 * if sparse { 0.24 } else { r.between(0.14, 0.245) };
                    let strum = r.between(0.004, 0.024);
                    for (j, &n) in notes.iter().enumerate() {
                        out.put(
                            tick,
                            strum * j as f32,
                            Note {
                                sound: Sound::Keys,
                                pitch: n,
                                gain: vel * r.between(0.85, 1.1),
                                gate: length,
                                pan: (j as f32 - 1.65) * 0.215,
                                ..Note::default()
                            },
                        );
                    }
                }
            }
        }

        if !sparse || pos.is_multiple_of(2) {
            for tick in 0..16 {
                let is_change = half_change && tick == 8;
                if tick > 0 && !is_change && (!g.bass.contains(&tick) || r.chance(0.17) || sparse) {
                    continue;
                }
                if fill && tick >= 12 {
                    break;
                }
                let deg = if tick >= 8 { other } else { root };
                let mut n = if tick >= 14 && bar % 2 == 1 {
                    self.pitch(self.degree(bar + 1, 0)) + r.pick(&[1, -1])
                } else {
                    self.pitch(
                        deg + if tick == 0 || is_change {
                            0
                        } else {
                            r.pick(&[0, 0, 4, 2, 0])
                        },
                    )
                };
                n = 32 + (n - 32).rem_euclid(12);
                if tick > 0 && !is_change && r.chance(0.24) {
                    n += 12;
                }
                let next_hit = g.bass.iter().copied().find(|&t| t > tick).unwrap_or(16);
                let gate = (next_hit - tick) as f32 * r.between(0.154, 0.244);
                out.put(
                    tick,
                    0.009,
                    Note {
                        sound: Sound::Bass,
                        pitch: n,
                        gain: r.between(0.235, 0.283),
                        gate,
                        pan: 0.,
                        ..Note::default()
                    },
                );
            }
        }
        self.drums(g, &mut r, sparse, lift, fill, out);
        if !ending && !sparse && (pos != 7 || bar % 16 == 7) {
            self.melody(bar, [root, other], lift, out);
        }
        out.notes[..out.len].sort_unstable_by(|a, b| a.beat.total_cmp(&b.beat));
    }

    fn drums(&self, g: Groove, r: &mut Rng, sparse: bool, lift: bool, fill: bool, out: &mut Bar) {
        for tick in 0..16 {
            let down = tick % 4 == 0;
            if tick == 0 || (!sparse && g.kick.contains(&tick) && (down || r.chance(0.91))) {
                if !(fill && tick >= 12) {
                    out.drum(tick, 0., Sound::Kick, if down { 0.68 } else { 0.54 }, 0.);
                }
            } else if !sparse && [3, 10, 14].contains(&tick) && r.chance(0.15) {
                out.drum(tick, 0.005, Sound::Kick, 0.36, 0.);
            }
            if g.snare.contains(&tick) {
                let rim = sparse || self.groove == 5;
                out.drum(
                    tick,
                    r.between(0.014, 0.038),
                    if rim { Sound::Rim } else { Sound::Snare },
                    if rim { 0.20 } else { 0.30 },
                    0.075,
                );
            } else if fill && [11, 14, 15].contains(&tick)
                || (!sparse && [3, 7, 10, 15].contains(&tick) && r.chance(0.18))
            {
                out.drum(tick, 0.014, Sound::Snare, r.between(0.067, 0.162), -0.14);
            }
            let count = if sparse { 4 } else { self.hat_pulses };
            if (tick * count) % 16 < count && (!fill || tick < 14) {
                let open = tick % 8 == 6 && !sparse && r.chance(0.42);
                let accent = if down {
                    0.080
                } else if tick % 2 == 0 {
                    0.102
                } else {
                    0.054
                };
                out.drum(
                    tick,
                    r.between(-0.009, 0.016),
                    if open { Sound::Open } else { Sound::Hat },
                    accent * r.between(0.71, 1.06),
                    -0.29,
                );
            }
            if lift && tick % 2 == 1 && r.chance(0.77) {
                out.drum(tick, 0.016, Sound::Shaker, r.between(0.034, 0.062), 0.42);
            }
        }
    }

    fn melody(&self, bar: u64, roots: [i32; 2], lift: bool, out: &mut Bar) {
        // A two-bar call/response, re-voiced against each new harmony. Keep its
        // contour through the verse, change the answer every fourth bar.
        let phrase = if lift { 2 } else { 0 } + bar % 2;
        let mut motif = self.seed.stream(3, phrase + 4 * (bar / 48));
        let mut mutate = self.seed.stream(4, bar);
        let grid = motif.pick(&[0, 1, 2, 3, 4, 6]);
        let mut tick: usize = grid;
        let mut degree = motif.pick(&[2, 4, 6, 7, 8]);
        let mut prev = 74;
        for i in 0..if lift { 7 } else { 5 } {
            if tick >= 16 {
                break;
            }
            let step = motif.pick(&[2, 2, 3, 4, 4, 6]);
            let answer = bar % 4 == 3 && i > 0;
            let displacement = if answer {
                mutate.pick(&[-2, -1, 1, 2])
            } else {
                0
            };
            let d = if i == 0 || tick.is_multiple_of(4) {
                (degree / 2) * 2
            } else {
                degree + displacement
            };
            let mut n = self.pitch(roots[tick / 8] + d);
            while n > prev + 6 {
                n -= 12;
            }
            while n < prev - 6 {
                n += 12;
            }
            if n < 65 {
                n += 12;
            }
            if n > 84 {
                n -= 12;
            }
            prev = n;
            if i == 0 || mutate.chance(if lift { 0.95 } else { 0.80 }) {
                out.put(
                    tick,
                    mutate.between(0.003, 0.034),
                    Note {
                        sound: Sound::Lead,
                        pitch: n,
                        gain: mutate.between(0.069, 0.113),
                        gate: step as f32 * mutate.between(0.126, 0.238),
                        pan: 0.12 + mutate.between(-0.09, 0.09),
                        ..Note::default()
                    },
                );
            }
            degree += motif.pick(&[-3, -2, -1, -1, 1, 1, 2, 3]);
            tick += step;
        }
    }
}

#[test]
fn arrangements_are_bounded_and_varied() {
    use std::collections::HashSet;
    let mut bar = Bar::new();
    let mut rhythms = HashSet::new();
    let mut melodies = HashSet::new();
    for n in 0..128 {
        let mut song = Score::new(Seed::parse(&n.to_string()));
        let mut rhythm = Vec::new();
        let mut melody = Vec::new();
        for b in 0..64 {
            song.plan(b, b == 63, &mut bar);
            let mut last = 0.;
            while let Some(v) = bar.pop(4.) {
                assert!(v.beat >= last && v.beat < 4. && v.gate > 0.);
                assert!(v.pitch == 0 || (30..=85).contains(&v.pitch));
                if b < 4 {
                    if v.sound == Sound::Lead {
                        melody.push(v.pitch);
                    }
                    if matches!(v.sound, Sound::Kick | Sound::Hat | Sound::Snare) {
                        rhythm.push((v.sound as u8, (v.beat * 4.).round() as u8));
                    }
                }
                last = v.beat;
            }
        }
        rhythms.insert(rhythm);
        melodies.insert(melody);
    }
    assert!(rhythms.len() > 100 && melodies.len() > 120);
}
