use crate::engine::{Config, Engine};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

const RATE: u32 = 48000;

pub fn wav(path: &Path, seconds: u32, conf: Config, demo: bool) -> io::Result<()> {
    let mut out = BufWriter::new(File::create_new(path)?);
    let frames = RATE * seconds;
    let bytes = frames * 4;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + bytes).to_le_bytes())?;
    out.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
    out.write_all(&RATE.to_le_bytes())?;
    out.write_all(&(RATE * 4).to_le_bytes())?;
    out.write_all(b"\x04\0\x10\0data")?;
    out.write_all(&bytes.to_le_bytes())?;

    let mut player = Engine::new(RATE, conf);
    for i in 0..frames {
        // A repeatable 32-second typing performance, independent of the UI.
        let period = match (i / RATE) % 32 {
            3..=6 => RATE / 3,
            7..=12 => RATE / 10,
            13..=16 => RATE / 5,
            21..=23 => RATE / 4,
            24..=28 => RATE / 8,
            _ => 0,
        };
        if demo && period > 0 && i.is_multiple_of(period) {
            player.tap(i as u64 * 1_000_000 / RATE as u64);
        }
        let fade = ((frames - 1 - i) as f32 / (RATE as f32 * 0.64)).min(1.);
        for sample in player.sample() {
            out.write_all(&((sample * fade * 32767.).round() as i16).to_le_bytes())?;
        }
    }
    out.flush()
}
