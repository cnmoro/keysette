use crate::bank::Bank;
use crate::fx::Room;
use crate::random::Seed;
use crate::score::{Bar, Score, Sound};
use crate::synth::{Buses, Stereo, Synth, sine};
use crate::tempo::Tempo;

#[derive(Clone, Copy)]
pub struct Config {
    pub seed: Seed,
    pub seconds: u32,
    pub low: f32,
    pub high: f32,
    pub volume: u32,
    pub follow: bool,
}

struct Deck {
    score: Score,
    synth: Synth,
    plan: Bar,
    bar: u64,
    preroll: bool,
}

impl Deck {
    fn new(rate: f32, seed: Seed, preroll: bool) -> Self {
        let mut deck = Self {
            score: Score::new(seed),
            synth: Synth::new(rate, seed.0),
            plan: Bar::new(),
            bar: 0,
            preroll,
        };
        deck.score.plan(0, preroll, &mut deck.plan);
        deck
    }
    fn advance(&mut self, ending: bool) {
        // The cue bar is a pickup. Play the full first phrase from its
        // beginning once the new deck owns the bass.
        if !self.preroll {
            self.bar += 1;
        }
        self.preroll = false;
        self.score.plan(self.bar, ending, &mut self.plan);
    }
    fn transition_beat(&self, beat: f32) -> f32 {
        if self.preroll { beat } else { beat + 4. }
    }
    fn frame(&mut self, beat: f32, db: f32, bank: &Bank) -> Buses {
        let tone = self.score.tone;
        while let Some(n) = self.plan.pop(beat) {
            if !self.preroll || !matches!(n.sound, Sound::Bass | Sound::Kick) {
                self.synth.note(n, tone, bank, db);
            }
        }
        self.synth.sample(db, tone.drift, bank)
    }
}

#[derive(Clone, Copy)]
struct Faders {
    low: f32,
    back: f32,
    high: f32,
    music: f32,
}

impl Faders {
    const FULL: Self = Self {
        low: 1.,
        back: 1.,
        high: 1.,
        music: 1.,
    };

    fn mix(beats: f32) -> (Self, Self) {
        // Incoming hats first. Change backbeat in the gap between snares.
        // Cut outgoing lows BEFORE the downbeat, so only one kick hits.
        let high = ((beats - 0.1) / 6.9).clamp(0., 1.);
        let back = ((beats - 2.0) / 0.86).clamp(0., 1.);
        let music = ((beats - 2.25) / 2.6).clamp(0., 1.);
        let low = ((beats - 3.35) / 0.65).clamp(0., 1.);
        let incoming = Self {
            high: sine(high * 0.25),
            back: sine(back * 0.25),
            music: sine(music * 0.25),
            low: if beats >= 4. { 1. } else { 0. },
        };
        let outgoing = Self {
            high: sine((1. - high) * 0.25),
            back: sine((1. - back) * 0.25),
            music: sine((1. - music) * 0.25),
            low: sine((1. - low) * 0.25),
        };
        (outgoing, incoming)
    }

    fn add(self, b: Buses, space: f32, dry: &mut Stereo, send: &mut Stereo) {
        for i in 0..2 {
            let music = b.music[i] * self.music;
            let back = b.back[i] * self.back;
            let high = b.high[i] * self.high;
            dry[i] += music + back + high + b.low[i] * self.low;
            send[i] += space * (music + 0.56 * back + 0.19 * high);
        }
    }
}

pub struct Engine {
    pub tempo: Tempo,
    pub config: Config,
    pub beat: f64,
    pub elapsed: f64,
    pub queued: bool,
    rate: f32,
    current: Deck,
    incoming: Option<Deck>,
    room: Room,
    bank: Bank,
    control: u8,
    volume: f32,
    smoothing: f32,
    gain: f32,
}

impl Engine {
    pub fn new(rate: u32, config: Config) -> Self {
        let rate = rate as f32;
        Self {
            tempo: Tempo::new(config.low, config.high),
            config,
            beat: 0.,
            elapsed: 0.,
            queued: false,
            current: Deck::new(rate, config.seed, false),
            incoming: None,
            rate,
            room: Room::new(rate),
            bank: Bank::new(),
            control: 0,
            volume: config.volume as f32 / 100.,
            gain: 0.,
            smoothing: 1. - (-95. / rate).exp(),
        }
    }
    pub fn seed(&self) -> Seed {
        self.current.score.seed
    }
    pub fn mix(&self) -> Option<f32> {
        self.incoming
            .as_ref()
            .map(|d| d.transition_beat(self.beat as f32) / 8.)
    }
    pub fn cue(&mut self) {
        if self.incoming.is_none() {
            self.queued = true;
        }
    }
    pub fn set_volume(&mut self, volume: u32) {
        self.volume = volume.min(100) as f32 / 100.;
    }
    pub fn tap(&mut self, micros: u64) {
        self.tempo.tap(micros);
    }

    fn downbeat(&mut self) {
        match self.incoming.as_mut() {
            Some(deck) if !deck.preroll => {
                self.current = self.incoming.take().unwrap();
                self.current.advance(false);
            }
            Some(deck) => {
                deck.advance(false);
                self.current.advance(true);
            }
            None if self.queued => {
                self.queued = false;
                self.elapsed = 0.;
                self.incoming = Some(Deck::new(self.rate, self.seed().next(), true));
                self.current.advance(true);
            }
            None => self.current.advance(false),
        }
    }

    pub fn sample(&mut self) -> Stereo {
        if self.control == 0 {
            self.tempo.step(32. / self.rate);
        }
        self.control = (self.control + 1) % 32;
        if self.beat >= 4. {
            self.beat -= 4.;
            self.downbeat();
        }
        let db = self.tempo.bpm() as f64 / (60. * self.rate as f64);
        let beat = self.beat as f32;
        let mut dry = [0.; 2];
        let mut send = [0.; 2];
        let old = self.current.frame(beat, db as f32, &self.bank);
        let old_space = self.current.score.tone.space;
        if let Some(next) = &mut self.incoming {
            let (a, b) = Faders::mix(next.transition_beat(beat));
            // Never unmute a stale bass envelope from the percussion pre-roll.
            let new = next.frame(beat, db as f32, &self.bank);
            a.add(old, old_space, &mut dry, &mut send);
            b.add(new, next.score.tone.space, &mut dry, &mut send);
        } else {
            Faders::FULL.add(old, old_space, &mut dry, &mut send);
        }
        self.beat += db;
        self.elapsed += 1. / self.rate as f64;
        if self.elapsed >= self.config.seconds as f64 {
            self.cue();
        }
        self.gain += (self.volume - self.gain) * self.smoothing;
        self.room.process(dry, send).map(|v| v * self.gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn config() -> Config {
        Config {
            seed: Seed::parse("ink"),
            seconds: 10,
            low: 100.,
            high: 120.,
            volume: 100,
            follow: true,
        }
    }

    #[test]
    fn bounded_audio_and_bar_aligned_transition() {
        let mut e = Engine::new(24000, config());
        let mut count = 0;
        let mut last = [0_f32; 2];
        let mut maximum = 0_f32;
        let mut sum = 0_f64;
        let mut peak = 0_f32;
        let mut start = None;
        for frame in 0..24_000 * 20 {
            let y = e.sample();
            for i in 0..2 {
                assert!(y[i].is_finite() && y[i].abs() <= 0.96);
                maximum = maximum.max((y[i] - last[i]).abs());
                peak = peak.max(y[i].abs());
                sum += y[i] as f64 * y[i] as f64;
            }
            last = y;
            if e.mix().is_some() {
                start.get_or_insert(frame);
                count += 1;
            }
        }
        let rms = (sum / (24_000. * 40.)).sqrt();
        println!(
            "mix at {start:?}, length {count} frames, rms {rms:.3}, peak {peak:.3}, max step {maximum:.3}"
        );
        assert_eq!(e.seed(), config().seed.next());
        assert!((start.unwrap() - 288_000_i32).abs() <= 1);
        assert!((count - 115_200_i32).abs() <= 1);
        assert!((0.07..0.45).contains(&rms));
    }

    #[test]
    fn pickup_does_not_consume_the_opening_phrase() {
        let mut e = Engine::new(48_000, config());
        e.cue();
        e.downbeat();
        assert_eq!(e.mix(), Some(0.));
        let deck = e.incoming.as_ref().unwrap();
        assert!(deck.preroll);
        let mut direct = Deck::new(48_000., deck.score.seed, false);
        e.downbeat();
        assert_eq!(e.mix(), Some(0.5));
        let next = e.incoming.as_mut().unwrap();
        assert!(!next.preroll);
        while let Some(note) = direct.plan.pop(4.) {
            assert_eq!(next.plan.pop(4.), Some(note));
        }
        assert!(next.plan.pop(4.).is_none());
        e.downbeat();
        assert_eq!(e.mix(), None);
        assert_eq!(e.current.bar, 1);
    }

    #[test]
    fn no_doubled_lows_and_continuous_clock() {
        for t in 0..8000 {
            let (a, b) = Faders::mix(t as f32 / 1000.);
            assert_eq!(a.low * b.low, 0.);
            assert!((a.music * a.music + b.music * b.music - 1.).abs() < 0.005);
        }
        let mut a = Engine::new(24000, config());
        let mut b = Engine::new(24000, config());
        for i in 0..24000 * 9 {
            if i == 7000 {
                a.cue();
            }
            if i % 2400 == 0 && i < 110000 {
                a.tap(i * 1000000 / 24000);
                b.tap(i * 1000000 / 24000);
            }
            let (x, y) = (a.sample(), b.sample());
            if i < 42000 {
                assert_eq!(x, y);
            }
            assert_eq!(a.beat, b.beat);
            assert_eq!(a.tempo.bpm(), b.tempo.bpm());
        }
        assert_ne!(a.seed(), b.seed());
    }
}
