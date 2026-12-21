//! Compose the whole eight-bar line before scheduling individual bars.
//! Each theme pairs a rhythm with a contour. Dynamic programming chooses
//! actual pitches that fit the harmony on both sides of each note.
use super::{Bar, Note, Sound, harmony::Chord};
use crate::random::Seed;

const LOW: i32 = 64;
const WIDTH: usize = 17;
const MAX: usize = 32;
type Cell = &'static [(u8, i8)];
// Sixteenths from the start of a two-bar call, and relative melodic height.
const CELLS: [Cell; 9] = [
    &[(3, 0), (6, 3), (10, 5), (12, 3), (18, -2), (22, 0)],
    &[(0, 5), (6, 2), (7, 0), (11, -2), (20, 0)],
    &[(2, 0), (5, 2), (8, 5), (14, 7), (17, 5), (22, 2), (24, 0)],
    &[(6, 0), (10, -2), (12, -5), (16, -2), (23, 2), (26, 0)],
    &[(0, 0), (3, -2), (6, 0), (9, 5), (14, 3), (20, 2)],
    &[(2, 3), (4, 5), (9, 0), (18, -2), (21, 0), (26, -4)],
    &[(4, 0), (7, 3), (8, 5), (14, 0), (22, -2)],
    &[(0, -3), (6, 0), (12, 2), (15, 5), (18, 3), (24, 0)],
    &[(5, 5), (8, 3), (10, 0), (15, 2), (20, 0)],
];

#[derive(Default, Clone, Copy)]
struct Point {
    tick: usize,
    goal: i32,
    pitch: i32,
    accent: f32,
}
pub(super) struct Line {
    notes: [Point; MAX],
    len: usize,
}

impl Line {
    pub fn write(seed: Seed, chart: &[Chord; 8], section: u64) -> Self {
        let mut r = seed.stream(21, section);
        let call = r.index(CELLS.len());
        let answer = (call + 1 + r.index(CELLS.len() - 1)) % CELLS.len();
        let center = 69 + r.index(6) as i32;
        let direction = r.pick(&[1, 1, -1]);
        let mut line = Self {
            notes: [Point::default(); MAX],
            len: 0,
        };
        // A B A B' with a shorter resolving answer. The rhythmic signature
        // survives chord substitutions and register changes.
        for (part, cell) in [call, answer, call, answer].into_iter().enumerate() {
            let shape = CELLS[cell];
            let shift = match part {
                1 => r.pick(&[-3, -2, 2]),
                3 => -2,
                _ => 0,
            };
            for (k, &(time, height)) in shape.iter().enumerate() {
                if part == 3 && k >= shape.len() - 1 {
                    break;
                }
                let close = part == 3 && k == shape.len() - 2;
                let goal = if close {
                    center - 3
                } else {
                    center + shift + height as i32 * direction
                };
                line.notes[line.len] = Point {
                    tick: part * 32 + time as usize,
                    goal,
                    pitch: 0,
                    accent: if k == 0 { 1. } else { r.between(0.67, 0.95) },
                };
                line.len += 1;
            }
        }
        line.solve(chart);
        line
    }

    fn solve(&mut self, chart: &[Chord; 8]) {
        let mut cost = [0; WIDTH];
        let mut from = [[0u8; WIDTH]; MAX];
        for (i, link) in from.iter_mut().enumerate().take(self.len) {
            let n = self.notes[i];
            let chord = chart[n.tick / 16];
            let mut next = [i32::MAX; WIDTH];
            for (j, total) in next.iter_mut().enumerate() {
                let pitch = LOW + j as i32;
                if !chord.contains(pitch) {
                    continue;
                }
                let register = (pitch - n.goal).abs() * 4;
                let space = (chord.notes[3] + 2 - pitch).max(0) * 3;
                let landing = if i + 1 == self.len && (pitch - chord.bass).rem_euclid(12) > 4 {
                    6
                } else {
                    0
                };
                let base = register + space + landing;
                if i == 0 {
                    *total = base;
                    continue;
                }
                let prev = self.notes[i - 1];
                let desired = n.goal - prev.goal;
                for (k, &prior) in cost.iter().enumerate() {
                    if prior == i32::MAX {
                        continue;
                    }
                    let step = j as i32 - k as i32;
                    let leap = (step.abs() - 5).max(0);
                    let penalty = if step == 0 && desired != 0 { 8 } else { 0 };
                    let continuity = if n.tick - prev.tick > 7 {
                        step.abs()
                    } else {
                        (step - desired).abs() * 2 + step.abs() + penalty
                    };
                    let value = prior + base + continuity + leap * leap * 5;
                    if value < *total {
                        *total = value;
                        link[j] = k as u8;
                    }
                }
            }
            cost = next;
        }
        let mut j = (0..WIDTH).min_by_key(|&idx| cost[idx]).unwrap();
        for i in (0..self.len).rev() {
            self.notes[i].pitch = LOW + j as i32;
            j = from[i][j] as usize;
        }
    }

    pub fn play(&self, bar: usize, variation: usize, gain: f32, out: &mut Bar) {
        for (i, n) in self.notes[..self.len].iter().enumerate() {
            if n.tick / 16 != bar {
                continue;
            }
            // Leave the end of a phrase open for the rhythm section.
            if variation == 1 && n.accent < 0.75 {
                continue;
            }
            let tick = n.tick % 16;
            let gap = if i + 1 == self.len {
                8
            } else {
                self.notes[i + 1].tick - n.tick
            };
            let space = gap.min(16 - tick);
            let lead = Note {
                pitch: n.pitch,
                sound: Sound::Lead,
                gain: gain * n.accent,
                gate: space.min(7) as f32 * 0.205,
                pan: 0.10,
                ..Note::default()
            };
            out.put(tick, 0.025, lead);

            // Play quiet dotted-eighth repeats on the same swung grid.
            // Leave a sixteenth clear before the next attack or chord.
            // Replaying the sample avoids bending pitch as the tempo moves.
            for (delay, level, pan) in [(3, 0.62, -0.56), (6, 0.23, 0.48)] {
                if delay + 1 >= space {
                    break;
                }
                out.put(
                    tick + delay,
                    0.025,
                    Note {
                        sound: Sound::Echo,
                        gain: lead.gain * level,
                        pan,
                        gate: ((space - delay - 1) as f32 * 0.25).min(0.58),
                        ..lead
                    },
                );
            }
        }
    }
}

#[test]
fn echoes_follow_swing_and_leave_room_for_the_next_attack() {
    let mut line = Line {
        notes: [Point::default(); MAX],
        len: 3,
    };
    for (i, tick) in [0, 8, 11].into_iter().enumerate() {
        line.notes[i] = Point {
            tick,
            pitch: 65 + i as i32,
            accent: 1.,
            ..Point::default()
        };
    }
    let mut out = Bar::new();
    out.swing = [0., 0.045, 0.06, 0.045];
    line.play(0, 0, 0.2, &mut out);
    let mut repeats = Vec::new();
    while let Some(n) = out.pop(4.) {
        if n.sound == Sound::Echo {
            repeats.push(n);
        }
    }
    assert_eq!(repeats.len(), 3);
    for (n, (tick, pitch)) in repeats.iter().zip([(3, 65), (6, 65), (14, 67)]) {
        let expected = tick as f32 * 0.25 + out.swing[tick % 4] + 0.025;
        assert!((n.beat - expected).abs() < 1e-5);
        assert_eq!(n.pitch, pitch);
        assert!(n.beat + n.gate < if pitch == 65 { 2. } else { 4. });
    }
}

#[test]
fn phrases_retain_rhythm_and_respect_harmony() {
    for i in 0..128 {
        let seed = Seed::parse(&i.to_string());
        let chart = super::harmony::charts(seed, false)[0];
        let line = Line::write(seed, &chart, 0);
        let part = |n| {
            line.notes[..line.len]
                .iter()
                .filter(|p| p.tick / 32 == n)
                .map(|p| p.tick % 32)
                .collect::<Vec<_>>()
        };
        assert_eq!(part(0), part(2));
        assert_ne!(part(0), part(1));
        assert!(part(3).len() < part(1).len());
        for point in &line.notes[..line.len] {
            assert!(chart[point.tick / 16].contains(point.pitch));
        }
        for pair in line.notes[..line.len].windows(2) {
            assert!((pair[0].pitch - pair[1].pitch).abs() <= 9);
        }
    }
}
