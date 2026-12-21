use crate::engine::{Config, Engine};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
};

#[derive(Default)]
pub struct Controls {
    pub tap: AtomicU64,
    pub pause: AtomicBool,
    pub next: AtomicBool,
    pub stop: AtomicBool,
    pub volume: AtomicU32,
    // Latest values only. A slow UI can skip a paint without blocking audio.
    pub bpm: AtomicU32,
    pub beat: AtomicU32,
    pub elapsed: AtomicU32,
    pub mix: AtomicU32,
    pub track: AtomicU32,
    pub online: AtomicBool,
    pub frames: AtomicU32,
    pub rate: AtomicU32,
}

impl Controls {
    pub fn new(conf: Config) -> Arc<Self> {
        let c = Arc::new(Self::default());
        c.volume.store(conf.volume, Relaxed);
        c.bpm.store((conf.low * 10.) as u32, Relaxed);
        c
    }
}

// All platforms use the same block processor. Only atomics cross the UI/audio
// boundary. No locks, disk I/O or heap allocations in fill().
pub struct Player {
    pub engine: Engine,
    pub rate: u32,
    previous: u64,
    level: f32,
}

impl Player {
    pub fn new(rate: u32, cfg: Config) -> Self {
        Self {
            engine: Engine::new(rate, cfg),
            rate,
            previous: 0,
            level: 1.,
        }
    }

    #[cfg(windows)]
    pub fn stopped(&self) -> bool {
        self.level == 0.
    }

    pub fn fill(&mut self, c: &Controls, output: &mut [[f32; 2]]) {
        let engine = &mut self.engine;
        let seed = engine.seed();
        let rate = self.rate;
        let mut level = self.level;
        let mut previous = self.previous;
        let paused = c.pause.load(Relaxed) || c.stop.load(Relaxed);
        let tap = c.tap.load(Relaxed);
        if tap != 0 && tap != previous && !paused {
            engine.tap(tap);
        }
        previous = tap;
        if c.next.swap(false, Relaxed) {
            engine.cue();
        }
        engine.set_volume(c.volume.load(Relaxed));
        for pair in output {
            level = (level
                + if paused {
                    -85. / rate as f32
                } else {
                    85. / rate as f32
                })
            .clamp(0., 1.);
            *pair = if level > 0. {
                engine.sample().map(|s| s * level)
            } else {
                [0.; 2]
            };
        }
        if engine.seed() != seed {
            c.track.fetch_add(1, Relaxed);
        }
        c.bpm
            .store((engine.tempo.bpm() * 10.).round() as u32, Relaxed);
        c.beat.store((engine.beat * 1000.) as u32, Relaxed);
        c.elapsed.store((engine.elapsed * 1000.) as u32, Relaxed);
        c.mix.store(
            engine
                .mix()
                .map_or(engine.queued as u32, |t| 2 + (t * 1000.) as u32),
            Relaxed,
        );
        c.online.store(true, Relaxed);
        self.previous = previous;
        self.level = level;
    }
}
