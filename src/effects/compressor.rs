//! Peak compression with a single gain envelope for the stereo pair.

const KNEE_DB: f64 = 6.0;

pub(super) struct Compressor {
    reduction_db: f64,
    pub(super) gain: f64,
}

impl Default for Compressor {
    fn default() -> Self {
        Self {
            reduction_db: 0.0,
            gain: 1.0,
        }
    }
}

impl Compressor {
    pub(super) fn next_frame(
        &mut self,
        input: [f64; 2],
        threshold: f64,
        slope: f64,
        attack: f64,
        release: f64,
    ) -> [f64; 2] {
        let peak = input[0].abs().max(input[1].abs());
        let above_threshold = 20.0_f64.mul_add(peak.log10(), -threshold);
        let half_knee = KNEE_DB * 0.5;
        let amount = if above_threshold > half_knee {
            above_threshold
        } else {
            (above_threshold + half_knee).max(0.0).powi(2) / (2.0 * KNEE_DB)
        };
        let target = amount * slope;
        let speed = if target > self.reduction_db {
            attack
        } else {
            release
        };
        self.reduction_db = speed.mul_add(target - self.reduction_db, self.reduction_db);
        if self.reduction_db < 1.0e-10 {
            self.reduction_db = 0.0;
        }
        self.gain = 10.0_f64.powf(-self.reduction_db * 0.05);
        input.map(|sample| sample * self.gain)
    }
}
