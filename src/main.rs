#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
#[cfg(windows)]
mod audio;
mod bank;
mod engine;
mod fx;
mod random;
mod score;
mod synth;
mod tempo;

mod player;
mod render;
mod ui;

use engine::Config;
use random::Seed;
use std::path::PathBuf;

const HELP: &str = "Keysette   /   Generative lo-fi\n\n\
--seed TEXT     Replay a seed or enter a phrase\n\
--length SEC   Time before cueing the next mix (default 150)\n\
--min BPM      Resting tempo (default 64)\n\
--max BPM     Fastest tempo (default 118)\n\
--volume %    Output level from 0 to 100 (default 55)\n\
--fixed             Start with keyboard input disabled\n\n\
--render FILE  Write a stereo WAV instead of opening the player\n\
--seconds N    Duration to render (default 32)\n\
--demo            Simulate typing during a WAV render\n\
--credits          Show instrument sources and licenses";

fn run() -> Result<(), String> {
    let mut conf = Config {
        seed: Seed::fresh(),
        seconds: 150,
        low: 64.,
        high: 118.,
        volume: 55,
        follow: true,
    };
    let mut path = None;
    let mut seconds = 32;
    let mut demo = false;
    let mut args = std::env::args().skip(1);
    while let Some(opt) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("Missing value for {opt}"))
        };
        let number = |v: String, lo: u32, hi: u32| {
            v.parse::<u32>()
                .ok()
                .filter(|x| (lo..=hi).contains(x))
                .ok_or_else(|| format!("{opt} needs an integer from {lo} to {hi}"))
        };
        match opt.as_str() {
            "--seed" => conf.seed = Seed::parse(&value()?),
            "--min" => conf.low = number(value()?, 45, 160)? as f32,
            "--max" => conf.high = number(value()?, 45, 160)? as f32,
            "--volume" => conf.volume = number(value()?, 0, 100)?,
            "--length" => conf.seconds = number(value()?, 12, 86400)?,
            "--seconds" => seconds = number(value()?, 1, 21600)?,
            "--render" => path = Some(PathBuf::from(value()?)),
            "--fixed" => conf.follow = false,
            "--demo" => demo = true,
            "--credits" => {
                message(include_str!("../assets/CREDITS.md"));
                return Ok(());
            }
            "--help" | "-h" => {
                message(HELP);
                return Ok(());
            }
            _ => return Err(format!("Unknown option {opt}\n\n{HELP}")),
        }
    }
    if conf.high < conf.low {
        return Err("Maximum BPM must be at least the minimum BPM".into());
    }
    if let Some(file) = path {
        return render::wav(&file, seconds, conf, demo)
            .map_err(|err| format!("Could not write {}\n{err}", file.display()));
    }
    if demo {
        return Err("Use --demo with --render FILE".into());
    }
    ui::run(conf)
}

fn message(text: &str) {
    eprintln!("{text}");
    #[cfg(windows)]
    ui::message(text);
}

fn main() {
    if let Err(err) = run() {
        message(&err);
        std::process::exit(1);
    }
}
