use super::*;
use crate::score::Score;
use std::f32::consts::TAU;

const BG: u32 = 0x171c25;
const INK: u32 = 0x212531;
const PAPER: u32 = 0xf6e9cc;
const WHITE: u32 = 0xfbf4e4;
const DIM: u32 = 0xa8b4c1;
const MINT: u32 = 0x8edabd;
const ORANGE: u32 = 0xff875f;
const GOLD: u32 = 0xf4ba5c;

#[cfg(unix)]
use super::desktop::Canvas;
#[cfg(windows)]
fn bgr(v: u32) -> u32 {
    (v & 0xff) << 16 | (v & 0xff00) | (v >> 16)
}
#[cfg(windows)]
pub(super) struct Canvas(HDC);
#[cfg(windows)]
impl Canvas {
    fn rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        unsafe {
            SetDCBrushColor(self.0, bgr(color));
            RoundRect(
                self.0,
                x * 2,
                y * 2,
                (x + w) * 2 + 1,
                (y + h) * 2 + 1,
                r * 4,
                r * 4,
            );
        }
    }
    fn dot(&self, x: i32, y: i32, r: i32, color: u32) {
        unsafe {
            SetDCBrushColor(self.0, bgr(color));
            Ellipse(
                self.0,
                (x - r) * 2,
                (y - r) * 2,
                (x + r) * 2 + 1,
                (y + r) * 2 + 1,
            );
        }
    }
    fn polygon<const N: usize>(&self, points: [(i32, i32); N], color: u32) {
        let points = points.map(|(x, y)| POINT { x: 2 * x, y: 2 * y });
        unsafe {
            SetDCBrushColor(self.0, bgr(color));
            Polygon(self.0, points.as_ptr(), N as i32);
        }
    }
    fn text(&self, x: i32, y: i32, size: i32, style: u8, color: u32, text: &str) {
        let family = match style {
            2 => w!("Consolas"),
            3 => w!("Georgia"),
            _ => w!("Segoe UI"),
        };
        let weight = if style == 1 || style == 3 { 700 } else { 400 };
        let wide: Vec<_> = text.encode_utf16().collect();
        unsafe {
            let font = CreateFontW(-size * 2, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 4, 0, family);
            let old = SelectObject(self.0, font);
            SetTextColor(self.0, bgr(color));
            TextOutW(self.0, x * 2, y * 2, wide.as_ptr(), wide.len() as i32);
            SelectObject(self.0, old);
            DeleteObject(font);
        }
    }
    fn tape(&self, progress: f32) {
        unsafe {
            let saved = SaveDC(self.0);
            IntersectClipRect(self.0, 188 * 2, 169 * 2, 332 * 2, 227 * 2);
            self.dot(147, 198, 73 - (progress * 24.) as i32, 0x11161d);
            self.dot(373, 198, 49 + (progress * 24.) as i32, 0x11161d);
            RestoreDC(self.0, saved);
        }
    }
}
impl Canvas {
    fn reel(&mut self, x: i32, angle: f32) {
        let y = 198;
        self.dot(x, y, 37, 0x10151b);
        self.dot(x, y, 33, 0x343744);
        self.dot(x, y, 28, PAPER);
        self.dot(x, y, 23, 0xbeb095);
        self.dot(x, y, 21, INK);
        for i in 0..6 {
            let a = angle + TAU * i as f32 / 6.;
            let (s, c) = a.sin_cos();
            let point = |r: f32, h: f32| {
                (
                    x + (r * c + h * s).round() as i32,
                    y + (r * s - h * c).round() as i32,
                )
            };
            self.polygon(
                [
                    point(13., -3.),
                    point(24., -4.),
                    point(24., 4.),
                    point(13., 3.),
                ],
                PAPER,
            );
        }
        self.dot(x, y, 7, 0x10151b);
        self.dot(x, y, 3, 0x575a61);
    }
}

fn time(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub(super) fn draw(c: &mut Canvas, a: &App) {
    let ctrl = &a.c;
    let pause = ctrl.pause.load(Relaxed);
    let online = ctrl.online.load(Relaxed);
    let bpm = ctrl.bpm.load(Relaxed);
    let follow = a.follow.get();
    let mix = ctrl.mix.load(Relaxed);
    let beat = ctrl.beat.load(Relaxed);
    let hover = a.hover.get();
    let seed = a.display_seed();
    let mut rng = seed.stream(50, 0);
    let title = format!(
        "{} {}",
        rng.pick(&[
            "Quiet", "Dusty", "Warm", "Last", "Night", "Soft", "Slow", "Sleepy", "Amber", "Blue",
            "Rainy", "Velvet", "Paper", "Hidden", "First", "Lazy"
        ]),
        rng.pick(&[
            "Ferry", "Light", "Static", "Steps", "Radio", "Rain", "Drive", "Park", "Bloom",
            "Train", "Dusk", "Clouds", "Hours", "Porch", "Vinyl", "Tide"
        ])
    );
    let (key, mode, keys) = Score::new(seed).label();
    let [one, two, three] = rng.pick(&[
        [ORANGE, GOLD, 0x50af9d],
        [0xd56f77, 0xf2a26a, 0x567e97],
        [0x6996ab, 0x97c9b5, 0xea9361],
        [0xc1819a, 0xf0b780, 0x737ea6],
    ]);
    c.rect(0, 0, W, H, 0, BG);
    for (i, color) in [ORANGE, GOLD, MINT].into_iter().enumerate() {
        let x = 24 + i as i32 * 10;
        c.polygon([(x, 47), (x + 7, 24), (x + 14, 24), (x + 7, 47)], color);
    }
    c.text(67, 15, 28, 1, WHITE, "Keysette");
    c.text(
        339,
        23,
        15,
        1,
        if follow { WHITE } else { DIM },
        "Follow typing",
    );
    c.rect(456, 25, 40, 22, 11, if follow { MINT } else { 0x4a5160 });
    c.dot(
        if follow { 485 } else { 467 },
        36,
        8,
        if follow { BG } else { WHITE },
    );

    // Cassette shell, screws, printed label and live tape transport.
    c.rect(24, 73, 472, 235, 16, 0x0d1119);
    c.rect(24, 69, 472, 235, 16, 0x515a64);
    c.rect(26, 71, 468, 231, 14, 0x343d48);
    for x in [38, 482] {
        for y in [83, 290] {
            c.dot(x, y, 5, 0x181e26);
            c.dot(x, y, 3, 0x626b74);
            c.rect(x - 2, y, 4, 1, 0, INK);
        }
    }
    c.rect(49, 84, 422, 202, 9, 0x141a21);
    c.rect(51, 86, 418, 198, 7, PAPER);
    c.text(68, 91, 26, 3, INK, &title);
    c.text(
        69,
        126,
        14,
        2,
        0x59554f,
        &format!("{key} {mode}  /  {keys}"),
    );
    c.rect(337, 99, 1, 40, 0, 0xc7ba9e);
    c.text(
        if bpm >= 995 { 349 } else { 369 },
        94,
        34,
        1,
        INK,
        &format!("{}", (bpm + 5) / 10),
    );
    c.text(416, 112, 14, 2, INK, "BPM");
    for (i, color) in [one, two, three].into_iter().enumerate() {
        c.rect(51, 153 + 30 * i as i32, 418, 30, 0, color);
    }
    c.rect(95, 149, 330, 98, 48, INK);
    c.rect(99, 153, 322, 90, 45, 0x11161d);
    c.rect(188, 169, 144, 58, 9, 0x464043);
    c.rect(193, 174, 134, 48, 6, 0x28262c);
    let secs = ctrl.elapsed.load(Relaxed);
    let progress = (secs as f32 / (1000. * a.config.seconds as f32)).clamp(0., 1.);
    c.tape(progress);
    for i in 0..4 {
        let active = beat / 1000 == i && !pause && online;
        c.rect(
            227 + i as i32 * 18,
            194,
            12,
            8,
            3,
            if active { GOLD } else { 0x655e56 },
        );
    }
    let angle = TAU * beat as f32 / 4000.;
    c.reel(147, angle);
    c.reel(373, angle + 0.32);
    let ratio = if mix >= 2 {
        (mix - 2) as f32 / 1000.
    } else {
        progress
    };
    c.text(
        68,
        254,
        15,
        2,
        INK,
        &if mix >= 2 {
            "MIX".to_owned()
        } else {
            time(secs / 1000)
        },
    );
    c.rect(127, 260, 266, 5, 2, 0xcebea2);
    if ratio > 0. {
        c.rect(127, 260, (266. * ratio) as i32, 5, 2, INK);
    }
    c.text(
        403,
        254,
        15,
        2,
        INK,
        &if mix >= 2 {
            format!("{:>3}%", (mix - 2) / 10)
        } else {
            time(a.config.seconds)
        },
    );

    c.dot(
        54,
        351,
        28,
        if hover == Button::Pause {
            0xffa17c
        } else {
            ORANGE
        },
    );
    if pause {
        c.polygon([(48, 341), (48, 361), (64, 351)], BG);
    } else {
        for x in [46, 56] {
            c.rect(x, 342, 6, 18, 1, BG);
        }
    }
    c.rect(
        96,
        328,
        126,
        46,
        23,
        if hover == Button::Next {
            0x424f60
        } else {
            0x303946
        },
    );
    c.polygon([(115, 344), (115, 358), (125, 351)], WHITE);
    c.rect(126, 344, 3, 14, 0, WHITE);
    c.text(
        139,
        340,
        15,
        1,
        WHITE,
        match mix {
            0 => "Next mix",
            1 => "Queued",
            _ => "Mixing",
        },
    );
    let vol = ctrl.volume.load(Relaxed) as i32;
    c.polygon(
        [
            (252, 347),
            (257, 347),
            (264, 341),
            (264, 361),
            (257, 355),
            (252, 355),
        ],
        DIM,
    );
    for i in 0..3 {
        let h = 3 + 2 * i;
        c.rect(
            268 + i * 4,
            351 - h,
            2,
            h * 2,
            1,
            if vol > i * 33 { MINT } else { 0x4a5461 },
        );
    }
    let fill = vol * 158 / 100;
    c.rect(292, 349, 158, 4, 2, 0x424e5d);
    c.rect(292, 349, fill, 4, 2, MINT);
    c.dot(
        292 + fill,
        351,
        if hover == Button::Volume { 8 } else { 6 },
        WHITE,
    );
    c.text(459, 342, 15, 2, DIM, &format!("{vol:>3}%"));
    c.rect(24, 392, 472, 1, 0, 0x303846);
    let status = if !online {
        "Waiting for an audio device…"
    } else if pause {
        "Paused  ·  Keyboard off"
    } else if !follow {
        "Steady tempo  ·  Keyboard off"
    } else if !a.registered.get() {
        "Keyboard unavailable  ·  Toggle to retry"
    } else if mix >= 2 {
        "Beat-matched transition"
    } else if mix == 1 {
        "Next mix starts on the downbeat"
    } else {
        a.scope.get()
    };
    let recent = a.start.elapsed().as_micros() as u64;
    let tap = ctrl.tap.load(Relaxed);
    let flash = tap != 0 && recent.saturating_sub(tap) < 130_000;
    c.dot(
        30,
        420,
        if flash { 6 } else { 4 },
        if !online || pause || !follow {
            DIM
        } else if flash {
            GOLD
        } else {
            MINT
        },
    );
    c.text(44, 409, 14, 0, DIM, status);
    let copied = a
        .copied
        .get()
        .is_some_and(|t| t.elapsed().as_secs_f32() < 1.6);
    c.text(
        416,
        409,
        14,
        1,
        if hover == Button::Copy || copied {
            WHITE
        } else {
            MINT
        },
        if copied { "Copied!" } else { "Copy seed" },
    );
}

#[cfg(windows)]
pub(super) fn paint(dc: HDC, app: &App) {
    unsafe {
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, W * 2, H * 2);
        let old = SelectObject(mem, bmp);
        SelectObject(mem, GetStockObject(NULL_PEN));
        SelectObject(mem, GetStockObject(DC_BRUSH));
        SetBkMode(mem, TRANSPARENT as i32);
        draw(&mut Canvas(mem), app);
        let w = (W as f32 * app.scale).round() as i32;
        let h = (H as f32 * app.scale).round() as i32;
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, null_mut());
        StretchBlt(dc, 0, 0, w, h, mem, 0, 0, W * 2, H * 2, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
}

#[cfg(windows)]
#[test]
#[ignore = "write an offscreen GDI preview to target"]
fn paint_preview() {
    let app = App::new(
        Config {
            seed: Seed::parse("raindrop"),
            seconds: 150,
            low: 64.,
            high: 118.,
            volume: 55,
            follow: true,
        },
        1.,
    );
    app.registered.set(true);
    app.c.online.store(true, Relaxed);
    app.c.beat.store(1725, Relaxed);
    app.c.bpm.store(1050, Relaxed);
    app.c.elapsed.store(86940, Relaxed);
    unsafe {
        let dc = GetDC(null_mut());
        let mem = CreateCompatibleDC(dc);
        let mut buf = null_mut();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W,
                biHeight: -H,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut buf, null_mut(), 0);
        assert!(!buf.is_null());
        let old = SelectObject(mem, bmp);
        paint(mem, &app);
        GdiFlush();
        let data = std::slice::from_raw_parts(buf.cast::<u8>(), (W * H * 4) as usize);
        std::fs::write("target/preview.bgra", data).unwrap();
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(null_mut(), dc);
    }
}
