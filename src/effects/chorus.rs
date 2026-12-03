//! Short, modulated delay taps driven by one stereo LFO.

use std::f64::consts::TAU;

use super::Ring;

const BASE_DELAY_MS: u16 = 16;
pub(super) const MAX_DEPTH_MS: u16 = 8;

pub(super) struct Chorus {
    delay: Ring,
    base_samples: f64,
    phase: f64,
}

impl Chorus {
    pub(super) fn new(hz: u32) -> Self {
        let maximum = (hz * u32::from(BASE_DELAY_MS + MAX_DEPTH_MS)).div_ceil(1000);
        Self {
            delay: Ring::new(maximum),
            base_samples: f64::from(hz) * f64::from(BASE_DELAY_MS) * 0.001,
            phase: 0.0,
        }
    }

    pub(super) fn next_frame(
        &mut self,
        input: [f64; 2],
        advance: f64,
        depth: f64,
        spread: f64,
    ) -> [f64; 2] {
        let [left, right] = [self.phase, self.phase + spread]
            .map(|phase| depth.mul_add(phase.sin(), self.base_samples));
        let wet = [self.delay.read(0, left), self.delay.read(1, right)];
        self.delay.push(input);
        self.phase = (self.phase + advance).rem_euclid(TAU);
        wet
    }

    pub(super) fn reset(&mut self) {
        self.delay.reset();
        self.phase = 0.0;
    }
}
