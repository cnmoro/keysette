//! A single immutable bank shared by both decks. Only the Engine constructor
//! decodes it. Each key zone contains an independent mono IMA ADPCM stream.
use crate::score::{Instrument, Sound, Tone};

const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

struct Sample {
    root: i32,
    rate: f32,
    pcm: Box<[f32]>,
}

impl Sample {
    fn decode(src: &mut &[u8]) -> Self {
        let root = src[0] as i32;
        let rate = u16::from_le_bytes(src[1..3].try_into().unwrap()) as f32;
        let size = u32::from_le_bytes(src[3..7].try_into().unwrap()) as usize;
        let (data, tail) = src[7..].split_at(size);
        *src = tail;
        let mut pcm = Vec::with_capacity(size * 2);
        let (mut pred, mut index) = (0_i32, 0_i32);
        for &byte in data {
            for nibble in [byte & 15, byte >> 4] {
                let step = STEPS[index as usize];
                let mut delta = step >> 3;
                if nibble & 4 != 0 {
                    delta += step;
                }
                if nibble & 2 != 0 {
                    delta += step >> 1;
                }
                if nibble & 1 != 0 {
                    delta += step >> 2;
                }
                pred = (pred + if nibble & 8 != 0 { -delta } else { delta }).clamp(-32768, 32767);
                index = (index + [-1, -1, -1, -1, 2, 4, 6, 8][(nibble & 7) as usize]).clamp(0, 88);
                pcm.push(pred as f32 / 32768.);
            }
        }
        Self {
            root,
            rate,
            pcm: pcm.into_boxed_slice(),
        }
    }
}

pub struct Bank([Sample; 32]);
impl Bank {
    pub fn new() -> Self {
        let mut src = include_bytes!("../assets/keys.ima").as_slice();
        let bank = Self(std::array::from_fn(|_| Sample::decode(&mut src)));
        assert!(src.is_empty());
        bank
    }
    fn nearest(&self, inst: Instrument, pitch: i32) -> usize {
        let zones = match inst {
            Instrument::Grand => 0..8,
            Instrument::Rhodes => 8..15,
            Instrument::Harp => 15..20,
        };
        zones
            .min_by_key(|&i| (self.0[i].root - pitch).abs())
            .unwrap()
    }

    pub fn select(&self, sound: Sound, pitch: i32, t: Tone, alt: usize, rate: f32) -> (usize, f32) {
        use Sound::*;
        let i = match sound {
            Keys => self.nearest(t.keys, pitch),
            Lead | Echo => self.nearest(t.lead, pitch),
            Kick => 20 + t.kit,
            Snare => 22 + t.kit,
            Rim => 24 + alt,
            Hat => 26 + alt,
            Shaker => 28,
            Open => 29,
            Ride => 30 + alt,
            Bass | Pad => unreachable!(),
        };
        let sample = &self.0[i];
        let ratio = match sound {
            Keys | Lead | Echo => 2f32.powf((pitch - sample.root) as f32 / 12.),
            Kick => t.drum_pitch * 0.83,
            Snare | Rim => t.drum_pitch * 0.89,
            _ => t.drum_pitch,
        };
        (i, sample.rate * ratio / rate)
    }
    #[inline]
    pub fn read(&self, sample: usize, pos: f32) -> Option<f32> {
        let data = &self.0[sample].pcm;
        let i = pos as usize;
        let b = *data.get(i + 1)?;
        Some(data[i] + (b - data[i]) * (pos - i as f32))
    }
}

#[test]
fn zones_have_valid_rates_audio_and_lengths() {
    let bank = Bank::new();
    for (i, s) in bank.0.iter().enumerate() {
        assert!((s.root == 0) == (i >= 20));
        assert!(s.rate == 18000. || s.rate == 24000.);
        assert!(s.pcm.len() > 5000);
        assert!(s.pcm.iter().any(|v| v.abs() > 0.12));
        assert!(s.pcm.last().unwrap().abs() < 0.01);
    }
}
