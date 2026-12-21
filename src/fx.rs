use crate::synth::{Noise, Stereo};

// Damped delays. Storage is allocated once, before the audio stream starts.
struct Line {
    data: Box<[f32]>,
    cursor: usize,
    lp: f32,
}
impl Line {
    fn new(rate: f32, seconds: f32) -> Self {
        Self {
            data: vec![0.; (rate * seconds) as usize].into_boxed_slice(),
            cursor: 0,
            lp: 0.,
        }
    }
    fn push(&mut self, input: f32, damp: f32) -> f32 {
        let delayed = self.data[self.cursor];
        self.data[self.cursor] = input;
        self.cursor += 1;
        if self.cursor == self.data.len() {
            self.cursor = 0;
        }
        self.lp += damp * (delayed - self.lp);
        self.lp
    }
}

// Keep the room running across the mix. Reflections can decay naturally even
// after the old deck is recycled.
pub struct Room {
    lines: [Line; 4],
    reflections: [f32; 4],
    echo: [Line; 2],
    early: [Line; 2],
    returns: Stereo,
    tone: Stereo,
    dc: Stereo,
    hiss: f32,
    dust: f32,
    noise: Noise,
    cutoff: f32,
    highpass: f32,
    probability: f32,
}

impl Room {
    pub fn new(rate: f32) -> Self {
        Self {
            lines: [0.0297, 0.0371, 0.0411, 0.0437].map(|s| Line::new(rate, s)),
            reflections: [0.; 4],
            echo: [0.312, 0.463].map(|s| Line::new(rate, s)),
            early: [0.0137, 0.0229].map(|s| Line::new(rate, s)),
            returns: [0.; 2],
            tone: [0.; 2],
            dc: [0.; 2],
            hiss: 0.,
            dust: 0.,
            noise: Noise::new(0x55aa64a3),
            cutoff: 1. - (-38600. / rate).exp(),
            highpass: 1. - (-91. / rate).exp(),
            probability: 2.35 / rate,
        }
    }

    pub fn process(&mut self, dry: Stereo, send: Stereo) -> Stereo {
        let [l, r] = self.returns;
        self.returns = [
            self.echo[0].push(send[1] + r * 0.29, 0.19),
            self.echo[1].push(send[0] + l * 0.29, 0.20),
        ];

        let [a, b, c, d] = self.reflections;
        // Orthonormal Hadamard feedback matrix with high-frequency absorption.
        let input = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d];
        for (i, v) in input.into_iter().enumerate() {
            let inject = send[i % 2] + self.returns[i % 2] * 0.33;
            self.reflections[i] = self.lines[i].push(v * 0.368 + inject, 0.31);
        }
        let air = self.noise.next();
        self.hiss += 0.42 * (air - self.hiss);
        self.dust *= 0.91;
        if air > 1. - 2. * self.probability {
            self.dust += self.noise.next() * 0.019;
        }
        let surface = self.hiss * 0.0048 + self.dust;
        // Short, asymmetric reflections give mono recordings space, while
        // the kick and bass stay dry and centered.
        let wet = [
            (a + c) * 0.45 + l * 0.43 + self.early[0].push(send[1], 0.36) * 0.68,
            (b + d) * 0.45 + r * 0.43 + self.early[1].push(send[0], 0.37) * 0.68,
        ];
        let mut output = [0.; 2];
        for i in 0..2 {
            let input = dry[i] + wet[i] + surface;
            self.tone[i] += self.cutoff * (input - self.tone[i]);
            self.dc[i] += self.highpass * (self.tone[i] - self.dc[i]);
            // Smooth bounded tape-like saturation, before the volume control.
            let x = (self.tone[i] - self.dc[i]) * 1.62;
            output[i] = 0.96 * x / (1. + x * x).sqrt();
        }
        output
    }
}
