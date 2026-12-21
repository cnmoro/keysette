//! Eight-bar harmonic forms. Degrees reference the parent major scale, so
//! major and relative-minor tracks keep the pitch relationship used by the DJ.
use crate::random::Seed;

#[derive(Clone, Copy)]
enum Quality {
    Major9,
    Minor9,
    Minor7,
    SixNine,
    Dominant9,
    Dominant7,
    HalfDim,
}
use Quality::*;

#[derive(Clone, Copy)]
struct Symbol(i32, Quality);
const I: Symbol = Symbol(0, Major9);
const HOME: Symbol = Symbol(0, SixNine);
const II: Symbol = Symbol(2, Minor9);
const III: Symbol = Symbol(4, Minor7);
const IV: Symbol = Symbol(5, Major9);
const V: Symbol = Symbol(7, Dominant9);
const VI: Symbol = Symbol(9, Minor9);
const AM: Symbol = Symbol(9, Minor7);
const E7: Symbol = Symbol(4, Dominant7);
const A7: Symbol = Symbol(9, Dominant7);
const FMIN: Symbol = Symbol(5, Minor7);
const BM: Symbol = Symbol(11, HalfDim);
const MAJOR: [[Symbol; 8]; 5] = [
    [I, VI, II, V, I, A7, II, V],
    [IV, III, II, I, IV, FMIN, III, VI],
    [I, III, IV, V, VI, III, II, V],
    [II, V, I, VI, II, V, HOME, A7],
    [IV, V, III, VI, II, V, I, HOME],
];
const MINOR: [[Symbol; 8]; 5] = [
    [VI, II, III, AM, IV, II, BM, E7],
    [VI, IV, I, III, VI, IV, II, E7],
    [II, III, VI, AM, II, V, III, E7],
    [VI, III, IV, I, II, III, IV, E7],
    [IV, III, VI, AM, IV, II, III, E7],
];

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Chord {
    pub bass: i32,
    pub notes: [i32; 4],
    pub tones: [i32; 5],
}

impl Chord {
    pub fn contains(self, pitch: i32) -> bool {
        self.tones.contains(&pitch.rem_euclid(12))
    }
}

fn realize(key: i32, symbol: Symbol, prior: [i32; 4], center: i32) -> Chord {
    let Symbol(offset, quality) = symbol;
    let root = (key + offset) % 12;
    // Bass provides the root for ninth voicings. The pianist has four
    // fingers free for the guide tones, fifth and upper extension.
    let intervals = match quality {
        Major9 => [4, 7, 11, 14],
        Minor9 => [3, 7, 10, 14],
        Minor7 => [0, 3, 7, 10],
        SixNine => [4, 7, 9, 14],
        Dominant9 => [4, 7, 10, 14],
        Dominant7 => [0, 4, 7, 10],
        HalfDim => [0, 3, 6, 10],
    };
    let mut best = i32::MAX;
    let mut notes = [0; 4];
    // Try both register choices for each note, including open voicings.
    // The 9th of a minor chord can rub against the 3rd in close position.
    // Give them separate octaves, and keep the lower part of the chord clear.
    for mask in 0..16 {
        let mut n = [0; 4];
        for (j, p) in n.iter_mut().enumerate() {
            *p = 49 + (root + intervals[j] - 49).rem_euclid(12) + 12 * ((mask >> j) & 1);
        }
        n.sort_unstable();
        if n[3] > 71 || n[3] - n[0] > 16 || n.windows(2).any(|w| w[1] - w[0] < 2) {
            continue;
        }
        let mut cost = 0;
        for (j, &p) in n.iter().enumerate() {
            let motion = (p - prior[j]).abs();
            let register = (p - (center + 3 * j as i32)).abs();
            cost += 2 * motion + register + (motion - 5).max(0) * 5;
        }
        if n[0] < 55 && n[1] - n[0] < 3 {
            cost += 12;
        }
        if cost < best {
            best = cost;
            notes = n;
        }
    }
    debug_assert_ne!(best, i32::MAX);
    let mut tones = [root; 5];
    for (j, n) in notes.iter().enumerate() {
        tones[j + 1] = n % 12;
    }
    Chord {
        bass: 34 + (root - 34).rem_euclid(12),
        notes,
        tones,
    }
}

pub(super) fn charts(seed: Seed, minor: bool) -> [[Chord; 8]; 2] {
    let mut r = seed.stream(17, 0);
    let k = r.index(5);
    let forms = if minor { MINOR } else { MAJOR };
    let contrast = if minor { MAJOR } else { MINOR };
    let b = r.index(5);
    let center = 53 + r.index(4) as i32;
    [forms[k], contrast[b]].map(|chart| {
        let mut prev = [54, 57, 61, 65];
        let mut out = [Chord::default(); 8];
        // Second pass also leads the last chord back to the beginning.
        for _ in 0..2 {
            for i in 0..8 {
                out[i] = realize(seed.pitch_set(), chart[i], prev, center);
                prev = out[i].notes;
            }
        }
        out
    })
}

#[test]
fn voicings_support_every_bass() {
    for i in 0..300 {
        for chart in charts(Seed(i), i % 2 == 0) {
            for c in chart {
                assert!(c.contains(c.bass));
                assert!((34..=45).contains(&c.bass));
                assert!(c.notes.windows(2).all(|w| w[1] - w[0] >= 2));
                assert!(c.notes.iter().all(|p| (49..=71).contains(p)));
            }
        }
    }
}
