use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seed(pub u128);

impl Seed {
    pub fn fresh() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let mut rng = Rng(now.as_nanos() as u64 ^ ((std::process::id() as u64) << 32));
        Self(((rng.bits() as u128) << 64) | rng.bits() as u128)
    }

    pub fn parse(s: &str) -> Self {
        if s.len() == 32
            && let Ok(v) = u128::from_str_radix(s, 16)
        {
            return Self(v);
        }
        let mut a = Rng(0x0e7e_2475_aca9_2891);
        let mut b = Rng(0x2331_ace2_bf99_c91b);
        for byte in s.bytes() {
            a.0 ^= byte as u64;
            b.0 ^= a.bits();
            a.0 ^= b.bits();
        }
        Self(((a.bits() as u128) << 64) | b.bits() as u128)
    }

    // Address independent musical decisions, so changing a hi-hat doesn't rewrite the harmony.
    pub fn stream(self, part: u64, index: u64) -> Rng {
        let mut r = Rng((self.0 >> 64) as u64 ^ part.wrapping_mul(0xda94_2042_e4dd_58b5));
        r.0 = r.bits() ^ self.0 as u64;
        Rng(r.bits() ^ index.wrapping_mul(0xd134_2543_de82_ef95))
    }

    pub fn pitch_set(self) -> i32 {
        (self.0 as u8 % 12) as i32
    }

    pub fn next(self) -> Self {
        // An odd increment on the upper 120 bits has a full 2^120 period. The low
        // byte selects the major scale shared by the track's relative modes.
        let high = self
            .0
            .wrapping_add(0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c100)
            & !255;
        let mut rng = self.stream(99, 0);
        let key = (self.pitch_set() + rng.pick(&[0, 5, 7, 5, 7])) % 12;
        Self(high | (key + 12 * rng.index(21) as i32) as u128)
    }
}

pub struct Rng(u64);

impl Rng {
    pub fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn unit(&mut self) -> f32 {
        (self.bits() >> 40) as f32 * (1.0 / 16777216.0)
    }
    pub fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
    pub fn index(&mut self, n: usize) -> usize {
        (((self.bits() >> 32) * n as u64) >> 32) as usize
    }
    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.index(items.len())]
    }
}

#[test]
fn seeds_roundtrip_and_mix_harmonically() {
    let mut s = Seed::parse("late night");
    for _ in 0..10_000 {
        assert_eq!(s, Seed::parse(&format!("{:032x}", s.0)));
        let next = s.next();
        assert_ne!(s, next);
        assert!(matches!(
            (next.pitch_set() - s.pitch_set()).rem_euclid(12),
            0 | 5 | 7
        ));
        s = next;
    }
}
