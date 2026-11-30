//! Bounded white noise with independent, deterministic state per generator.

pub(crate) struct Noise(u32);

impl Noise {
    pub(crate) fn new(stage: usize) -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The generator seed uses the low 32 bits of the stage id"
        )]
        let seed = stage as u32;
        let initial = 0x9E37_79B9_u32.wrapping_mul(seed.wrapping_add(1));
        Self(if initial == 0 { 1 } else { initial })
    }

    pub(crate) fn next_sample(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        2.0 * f64::from(self.0) / f64::from(u32::MAX) - 1.0
    }
}
