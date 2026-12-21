use crate::{engine::Config, player::Controls, random::Seed};
#[cfg(windows)]
use std::ptr::{null, null_mut};
use std::{
    cell::Cell,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Instant,
};
#[cfg(windows)]
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{DataExchange::*, LibraryLoader::*, Memory::*},
        UI::{
            HiDpi::*,
            Input::{KeyboardAndMouse::*, *},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};
mod face;

const W: i32 = 520;
const H: i32 = 448;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{message, run};
#[cfg(unix)]
mod desktop;
#[cfg(unix)]
pub use desktop::run;
#[cfg(unix)]
mod input;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Button {
    Pause,
    Next,
    Follow,
    Volume,
    Copy,
    #[default]
    None,
}

fn hit(x: i32, y: i32) -> Button {
    match (x, y) {
        (20..=86, 320..=382) => Button::Pause,
        (96..=222, 325..=377) => Button::Next,
        (333..=500, 12..=60) => Button::Follow,
        (282..=460, 325..=378) => Button::Volume,
        (386..=502, 398..=441) => Button::Copy,
        _ => Button::None,
    }
}

struct App {
    c: Arc<Controls>,
    config: Config,
    #[cfg(windows)]
    scale: f32,
    track: Cell<u32>,
    seed: Cell<Seed>,
    start: Instant,
    follow: Cell<bool>,
    registered: Cell<bool>,
    #[cfg(windows)]
    keys: win::Keys,
    scope: Cell<&'static str>,
    hover: Cell<Button>,
    dragging: Cell<bool>,
    copied: Cell<Option<Instant>>,
}

impl App {
    fn new(config: Config, _scale: f32) -> Self {
        Self {
            c: Controls::new(config),
            config,
            #[cfg(windows)]
            scale: _scale,
            track: Cell::new(0),
            seed: Cell::new(config.seed),
            start: Instant::now(),
            follow: Cell::new(config.follow),
            registered: Cell::new(false),
            #[cfg(windows)]
            keys: win::Keys::default(),
            scope: Cell::new("Type in any app to change the tempo"),
            hover: Cell::default(),
            dragging: Cell::new(false),
            copied: Cell::new(None),
        }
    }
    fn display_seed(&self) -> Seed {
        let track = self.c.track.load(Relaxed);
        while self.track.get() != track {
            self.seed.set(self.seed.get().next());
            self.track.set(self.track.get().wrapping_add(1));
        }
        if self.c.mix.load(Relaxed) >= 502 {
            self.seed.get().next()
        } else {
            self.seed.get()
        }
    }
}
