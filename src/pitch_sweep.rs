//! Authored exponential pitch sweep and its per-trigger state.

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PitchSweep {
    pub(crate) start_hz: f32,
    pub(crate) end_hz: f32,
    pub(crate) time_ms: f32,
}

impl Default for PitchSweep {
    fn default() -> Self {
        Self {
            start_hz: 120.0,
            end_hz: 45.0,
            time_ms: 40.0,
        }
    }
}

impl PitchSweep {
    pub(crate) const FREQUENCY: std::ops::RangeInclusive<f32> = 20.0..=4000.0;
    pub(crate) const TIME: std::ops::RangeInclusive<f32> = 1.0..=2000.0;

    pub(crate) fn validate(self) -> Result<(), &'static str> {
        if !Self::FREQUENCY.contains(&self.start_hz)
            || !Self::FREQUENCY.contains(&self.end_hz)
            || !Self::TIME.contains(&self.time_ms)
        {
            return Err(
                "Pitch sweep needs frequencies from 20 to 4000 Hz and a time from 1 to 2000 ms",
            );
        }
        Ok(())
    }

    pub(crate) fn prepare(self, sample_rate: u32, pitch_ratio: f64) -> Result<Sweep, &'static str> {
        self.validate()?;
        let sample_rate = f64::from(sample_rate);
        let remaining = (f64::from(self.time_ms) * sample_rate / 1000.0).round();
        let tune = |frequency| (f64::from(frequency) * pitch_ratio).min(0.45 * sample_rate);
        let frequency = tune(self.start_hz);
        let target = tune(self.end_hz);
        Ok(Sweep {
            frequency,
            target,
            multiplier: (target / frequency).powf(remaining.recip()),
            remaining,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sweep {
    frequency: f64,
    target: f64,
    multiplier: f64,
    remaining: f64,
}

impl Sweep {
    pub(crate) const fn frequency(self) -> f64 {
        self.frequency
    }

    pub(crate) fn advance(&mut self) {
        if self.remaining > 1.0 {
            self.frequency *= self.multiplier;
            self.remaining -= 1.0;
        } else {
            self.frequency = self.target;
            self.remaining = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PitchSweep;

    #[test]
    fn kick_sweep_starts_high_and_completes_its_exponential_drop() -> Result<(), &'static str> {
        let settings = PitchSweep::default();
        let mut sweep = settings.prepare(48_000, 1.0)?;
        assert!((sweep.frequency() - 120.0).abs() < f64::EPSILON);
        for _ in 0..960 {
            sweep.advance();
        }
        assert!((sweep.frequency() - (120.0 * 45.0_f64).sqrt()).abs() < 1e-9);
        for _ in 0..960 {
            sweep.advance();
        }
        assert!((sweep.frequency() - 45.0).abs() < f64::EPSILON);
        assert!((settings.prepare(48_000, 1.0)?.frequency() - 120.0).abs() < f64::EPSILON);
        assert!((settings.prepare(48_000, 2.0)?.frequency() - 240.0).abs() < f64::EPSILON);
        Ok(())
    }
}
