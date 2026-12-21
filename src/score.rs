//! Bar planner. All note positions and gates are expressed in quarter notes.
//! A fixed-capacity event list keeps the audio thread allocation free.
mod groove;
mod harmony;
mod melody;

use crate::random::Seed;
use groove::{Band, Part};
use harmony::Chord;
use melody::Line;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sound {
    #[default]
    Kick,
    Snare,
    Rim,
    Hat,
    Open,
    Shaker,
    Ride,
    Bass,
    Keys,
    Pad,
    Lead,
    Echo,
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
    swing: [f32; 4],
}

impl Bar {
    pub fn new() -> Self {
        Self {
            notes: [Note::default(); 96],
            len: 0,
            cursor: 0,
            swing: [0.; 4],
        }
    }
    fn put(&mut self, tick: usize, offset: f32, mut n: Note) {
        n.beat = (tick as f32 * 0.25 + self.swing[tick % 4] + offset).clamp(0., 3.994);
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

const NAMES: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

#[derive(Clone, Copy, Debug)]
pub enum Instrument {
    Grand,
    Rhodes,
    Harp,
}

#[derive(Clone, Copy)]
pub struct Tone {
    pub keys: Instrument,
    pub lead: Instrument,
    pub color: f32,
    pub drum_pitch: f32,
    pub kit: usize,
    pub drift: f32,
    pub space: f32,
}

impl Tone {
    fn choose(seed: Seed) -> (Self, bool) {
        use Instrument::*;
        let mut r = seed.stream(0, 0);
        let minor = r.chance(0.52);
        let (keys, lead) = r.pick(&[
            (Grand, Rhodes),
            (Rhodes, Grand),
            (Grand, Grand),
            (Rhodes, Harp),
            (Rhodes, Rhodes),
            (Grand, Harp),
        ]);
        (
            Self {
                keys,
                lead,
                color: r.between(0.67, 1.05),
                drum_pitch: r.between(0.87, 1.025),
                kit: r.index(2),
                drift: r.between(0.0013, 0.003),
                space: r.between(0.16, 0.29),
            },
            minor,
        )
    }
}

pub struct Score {
    pub seed: Seed,
    pub tone: Tone,
    charts: [[Chord; 8]; 2],
    lines: [Line; 2],
    band: Band,
    form: [usize; 6],
}

impl Score {
    pub fn label(seed: Seed) -> (&'static str, &'static str, &'static str) {
        let (tone, minor) = Tone::choose(seed);
        let key = (seed.pitch_set() + if minor { 9 } else { 0 }) % 12;
        (
            NAMES[key as usize],
            if minor { "minor" } else { "major" },
            match tone.keys {
                Instrument::Grand => "Grand",
                Instrument::Rhodes => "Rhodes",
                Instrument::Harp => "Harp",
            },
        )
    }

    pub fn new(seed: Seed) -> Self {
        let (tone, minor) = Tone::choose(seed);
        let charts = harmony::charts(seed, minor);
        let lines = std::array::from_fn(|i| Line::write(seed, &charts[i], i as u64));
        let form =
            seed.stream(26, 0)
                .pick(&[[0, 0, 1, 0, 1, 0], [0, 1, 0, 0, 1, 0], [0, 0, 1, 1, 0, 0]]);
        Self {
            seed,
            tone,
            charts,
            lines,
            band: Band::new(seed),
            form,
        }
    }

    pub fn plan(&mut self, bar: u64, ending: bool, out: &mut Bar) {
        out.len = 0;
        out.cursor = 0;
        out.swing = self.band.swing;
        let pos = (bar % 8) as usize;
        let section = (bar / 8 % 6) as usize;
        let theme = self.form[section];
        // A fresh melodic pair each long cycle. Reuse the band's groove and
        // charts so a long track stays identifiable through the variation.
        if bar > 0 && bar.is_multiple_of(48) {
            self.lines = std::array::from_fn(|i| {
                Line::write(self.seed, &self.charts[i], bar / 24 + i as u64)
            });
        }
        let next_theme = self.form[((bar + 1) / 8 % 6) as usize];
        let quiet = !ending && ((section == 3 && pos < 4) || (section == 5 && pos >= 6));
        let lift = !ending && (section == 2 || section == 4);
        let part = Part {
            chord: self.charts[theme][pos],
            next: self.charts[next_theme][(pos + 1) % 8],
            bar,
            quiet,
            lift,
            ending,
        };
        self.band.play(&part, self.seed, out);
        let space = section == 1 && pos >= 6 || section == 3 && pos < 2 || section == 5 && pos >= 4;
        if !ending && !space {
            let gain = match self.tone.lead {
                Instrument::Grand => 0.235,
                Instrument::Rhodes => 0.226,
                Instrument::Harp => 0.217,
            };
            self.lines[theme].play(pos, section, gain, out);
        }
        out.notes[..out.len].sort_unstable_by(|a, b| a.beat.total_cmp(&b.beat));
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
                    if matches!(
                        v.sound,
                        Sound::Kick | Sound::Hat | Sound::Snare | Sound::Rim
                    ) {
                        rhythm.push((v.sound as u8, (v.beat * 24.).round() as u8));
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
