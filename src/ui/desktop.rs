//! SDL owns windowing and the playback device on Linux and macOS. Draw the
//! same cassette layout into a 2x software framebuffer using local fonts.
use super::input::Input;
use super::*;
use crate::player::Player;
use font8x8::UnicodeFonts;
use fontdue::{Font, FontSettings, Metrics};
use sdl2::{
    audio::{AudioCallback, AudioSpecDesired},
    event::Event,
    keyboard::Keycode,
    mouse::MouseButton,
    pixels::PixelFormatEnum,
};
use std::{collections::HashMap, thread, time::Duration};

struct Output {
    player: Player,
    controls: Arc<Controls>,
}
impl AudioCallback for Output {
    type Channel = f32;
    fn callback(&mut self, buffer: &mut [f32]) {
        let (frames, tail) = buffer.as_chunks_mut::<2>();
        self.player.fill(&self.controls, frames);
        tail.fill(0.);
    }
}

fn device(
    sdl: &sdl2::Sdl,
    conf: Config,
    c: Arc<Controls>,
) -> Result<sdl2::audio::AudioDevice<Output>, String> {
    let audio = sdl.audio()?;
    let spec = AudioSpecDesired {
        freq: Some(48000),
        channels: Some(2),
        samples: Some(256),
    };
    audio.open_playback(None, &spec, move |actual| {
        let rate = actual.freq as u32;
        c.rate.store(rate, Relaxed);
        c.frames.store(actual.samples.into(), Relaxed);
        Output {
            player: Player::new(rate, conf),
            controls: c,
        }
    })
}

pub fn run(config: Config) -> Result<(), String> {
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let app = App::new(config, 1.);
    let window = video
        .window("Keysette", W as u32, H as u32)
        .position_centered()
        .allow_highdpi()
        .build()
        .map_err(|e| e.to_string())?;
    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "linear");
    let mut screen = window.into_canvas().build().map_err(|e| e.to_string())?;
    let creator = screen.texture_creator();
    let mut texture = creator
        .create_texture_streaming(PixelFormatEnum::ARGB8888, (W * 2) as u32, (H * 2) as u32)
        .map_err(|e| e.to_string())?;
    let mut canvas = Canvas::new();
    let mut events = sdl.event_pump()?;
    let mut source = None;
    let output = device(&sdl, config, app.c.clone())?;
    output.resume();
    let mut repaint = Instant::now();
    'running: loop {
        let mut local = false;
        for event in events.poll_iter() {
            let button = match event {
                Event::Quit { .. } => break 'running,
                Event::KeyDown {
                    keycode: Some(code),
                    repeat: false,
                    ..
                } => match code {
                    Keycode::F8 => Button::Pause,
                    Keycode::F9 => Button::Next,
                    Keycode::F10 => Button::Follow,
                    _ => {
                        local = true;
                        Button::None
                    }
                },
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => {
                    let button = hit(x, y);
                    app.dragging.set(button == Button::Volume);
                    if button == Button::Volume {
                        volume(&app, x);
                    }
                    button
                }
                Event::MouseButtonUp { .. } => {
                    app.dragging.set(false);
                    Button::None
                }
                Event::MouseMotion { x, y, .. } => {
                    app.hover.set(hit(x, y));
                    if app.dragging.get() {
                        volume(&app, x);
                    }
                    Button::None
                }
                _ => Button::None,
            };
            match button {
                Button::Pause => {
                    app.c.pause.fetch_xor(true, Relaxed);
                }
                Button::Next => app.c.next.store(true, Relaxed),
                Button::Follow => app.follow.set(!app.follow.get()),
                Button::Copy => {
                    let seed = format!("{:032x}", app.display_seed().0);
                    if video.clipboard().set_clipboard_text(&seed).is_ok() {
                        app.copied.set(Some(Instant::now()));
                    }
                }
                _ => {}
            }
        }
        let active = app.follow.get() && !app.c.pause.load(Relaxed);
        app.registered.set(active);
        if active {
            let input = source.get_or_insert_with(Input::open);
            if input.poll() || (local && input.local()) {
                app.c
                    .tap
                    .store(1 + app.start.elapsed().as_micros() as u64, Relaxed);
            }
            app.scope.set(input.scope());
        } else {
            source = None;
            app.c.tap.store(0, Relaxed);
        }
        if Instant::now() >= repaint {
            face::draw(&mut canvas, &app);
            // One ARGB8888 pixel is a native u32, memory valid through update.
            let pixels = unsafe {
                std::slice::from_raw_parts(
                    canvas.pixels.as_ptr().cast::<u8>(),
                    canvas.pixels.len() * 4,
                )
            };
            texture
                .update(None, pixels, W as usize * 8)
                .map_err(|e| e.to_string())?;
            screen.copy(&texture, None, None)?;
            screen.present();
            repaint = Instant::now() + Duration::from_millis(36);
        }
        thread::sleep(Duration::from_millis(5));
    }
    app.c.stop.store(true, Relaxed);
    thread::sleep(Duration::from_millis(28));
    output.pause();
    Ok(())
}

fn volume(a: &App, x: i32) {
    a.c.volume
        .store(((x - 292) * 100 / 158).clamp(0, 100) as u32, Relaxed);
}

const STRIDE: i32 = W * 2;
type GlyphCache = HashMap<(u8, i32, char), (Metrics, Vec<u8>)>;
pub(super) struct Canvas {
    pixels: Vec<u32>,
    fonts: [Option<Font>; 4],
    cache: GlyphCache,
}

fn font(files: &[&str]) -> Option<Font> {
    files.iter().find_map(|path| {
        Font::from_bytes(
            std::fs::read(path).ok()?,
            FontSettings {
                load_substitutions: false,
                ..FontSettings::default()
            },
        )
        .ok()
    })
}

impl Canvas {
    fn new() -> Self {
        let fonts = [
            font(&[
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
            ]),
            font(&[
                "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            ]),
            font(&[
                "/System/Library/Fonts/Menlo.ttc",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            ]),
            font(&[
                "/System/Library/Fonts/Supplemental/Georgia Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf",
                "/usr/share/fonts/TTF/DejaVuSerif-Bold.ttf",
            ]),
        ];
        Self {
            pixels: vec![0; (W * H * 4) as usize],
            fonts,
            cache: HashMap::new(),
        }
    }

    fn span(&mut self, y: i32, x: i32, right: i32, color: u32) {
        if !(0..2 * H).contains(&y) {
            return;
        }
        let start = y * STRIDE;
        let l = start + x.max(0);
        let r = start + right.min(STRIDE);
        if l < r {
            self.pixels[l as usize..r as usize].fill(color | 0xff000000);
        }
    }

    pub(super) fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        let r = (2 * r).min(w).min(h);
        for dy in 0..2 * h {
            let dist = (r - dy.min(2 * h - 1 - dy)).max(0);
            let offset = r - ((r * r - dist * dist) as f32).sqrt().round() as i32;
            self.span(y * 2 + dy, x * 2 + offset, (x + w) * 2 - offset, color);
        }
    }

    pub(super) fn dot(&mut self, x: i32, y: i32, r: i32, color: u32) {
        self.rect(x - r, y - r, r * 2, r * 2, r, color);
    }

    pub(super) fn tape(&mut self, progress: f32) {
        let amount = (progress * 24.) as i32;
        for (x, r) in [(147, 73 - amount), (373, 49 + amount)] {
            for y in 338..454 {
                let d = y - 396;
                let w = ((4 * r * r - d * d) as f32).sqrt() as i32;
                self.span(y, (x * 2 - w).max(376), (x * 2 + w).min(664), 0x11161d);
            }
        }
    }

    pub(super) fn polygon<const N: usize>(&mut self, points: [(i32, i32); N], color: u32) {
        let lo = points.iter().map(|v| v.1).min().unwrap();
        let hi = points.iter().map(|v| v.1).max().unwrap();
        for y in lo * 2..hi * 2 {
            let mut edges = [0; N];
            let mut count = 0;
            for i in 0..N {
                let (x1, y1) = points[i];
                let (x2, y2) = points[(i + 1) % N];
                if (y1 * 2 > y) != (y2 * 2 > y) {
                    edges[count] = x1 * 2 + (y - 2 * y1) * (x2 - x1) / (y2 - y1);
                    count += 1;
                }
            }
            edges[..count].sort_unstable();
            for edge in edges[..count].as_chunks::<2>().0 {
                self.span(y, edge[0], edge[1], color);
            }
        }
    }

    pub(super) fn text(&mut self, x: i32, y: i32, size: i32, style: u8, color: u32, text: &str) {
        let mut left = 2 * x;
        let base = 2 * (y + size);
        let Some(font) = self.fonts[style as usize].as_ref() else {
            let k = (size / 5).max(1);
            for ch in text.chars() {
                let glyph = font8x8::BASIC_FONTS.get(ch).unwrap_or_default();
                for (row, bits) in glyph.iter().enumerate() {
                    for col in 0..8 {
                        if bits & (1 << col) != 0 {
                            for j in 0..k {
                                self.span(
                                    base - 8 * k + row as i32 * k + j,
                                    left + col * k,
                                    left + (col + 1) * k,
                                    color,
                                );
                            }
                        }
                    }
                }
                left += 8 * k;
            }
            return;
        };
        let px = if style == 1 || style == 3 {
            size as f32 * 1.81
        } else {
            size as f32 * 1.96
        };
        for ch in text.chars() {
            let (m, bitmap) = self
                .cache
                .entry((style, size, ch))
                .or_insert_with(|| font.rasterize(ch, px));
            let top = base - m.height as i32 - m.ymin;
            for (j, &alpha) in bitmap.iter().enumerate() {
                if alpha == 0 {
                    continue;
                }
                let x = left + m.xmin + (j % m.width) as i32;
                let y = top + (j / m.width) as i32;
                if !(0..STRIDE).contains(&x) || !(0..H * 2).contains(&y) {
                    continue;
                }
                let dst = &mut self.pixels[(y * STRIDE + x) as usize];
                let a = alpha as u32;
                let mix = |shift: u32| {
                    ((((color >> shift) & 255) * a + ((*dst >> shift) & 255) * (255 - a)) / 255)
                        << shift
                };
                *dst = 0xff000000 | mix(16) | mix(8) | mix(0);
            }
            left += m.advance_width.round() as i32;
        }
    }
}

#[test]
#[ignore = "opens the default SDL audio device silently and draws a preview"]
fn desktop_smoke() {
    let cfg = Config {
        seed: Seed::parse("raindrop"),
        seconds: 150,
        low: 64.,
        high: 118.,
        volume: 0,
        follow: false,
    };
    let app = App::new(cfg, 1.);
    let sdl = sdl2::init().unwrap();
    let output = device(&sdl, cfg, app.c.clone()).unwrap();
    output.resume();
    for n in 1..=12 {
        app.c.tap.store(n * 100_000, Relaxed);
        thread::sleep(Duration::from_millis(100));
    }
    output.pause();
    assert!(app.c.online.load(Relaxed) && (690..900).contains(&app.c.bpm.load(Relaxed)));
    let mut canvas = Canvas::new();
    app.c.volume.store(55, Relaxed);
    face::draw(&mut canvas, &app);
    assert_ne!(
        canvas.pixels[0],
        canvas.pixels[(100 * STRIDE + 140) as usize * 2]
    );
    let mut bytes = Vec::new();
    for p in canvas.pixels.chunks(STRIDE as usize * 2) {
        for pixel in p[..STRIDE as usize].iter().step_by(2) {
            bytes.extend(pixel.to_le_bytes());
        }
    }
    std::fs::create_dir_all("target").unwrap();
    std::fs::write("target/unix.bgra", bytes).unwrap();
}
