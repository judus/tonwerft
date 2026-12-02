//! Resonant state-variable and four-pole low-pass filters.
//!
//! Trapezoidal state-variable filter derived from Andrew Simper's analysis:
//! <https://cytomic.com/files/dsp/SvfLinearTrapezoidalSin.pdf>.

use crate::{generator::Note, performance::Wheels};
use std::f64::consts::{FRAC_1_SQRT_2, PI};

pub(crate) const MAX_CUTOFF_OCTAVES: f32 = 4.0;

const MAX_Q: f64 = 4.0;
const MODULATION_INTERVAL: u8 = 16;
const MAX_LADDER_FEEDBACK: f64 = 3.85;
const MAX_RESONANT_FEEDBACK: f64 = 4.3;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum KeyTracking {
    #[default]
    Off,
    Half,
    Full,
}

impl KeyTracking {
    #[cfg(all(feature = "desktop", target_os = "linux"))]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Half => "Half",
            Self::Full => "Full",
        }
    }

    fn octaves(self, note: Note) -> f64 {
        let ratio = match self {
            Self::Off => 0.0,
            Self::Half => 0.5,
            Self::Full => 1.0,
        };
        (f64::from(note.number()) - 60.0) * ratio / 12.0
    }
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Response {
    #[default]
    LowHigh,
    BandPass,
    LowPass24,
    ResonantLowPass24,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Settings {
    cutoff_hz: f64,
    wheel_depths: Wheels,
    sample_rate: f64,
    damping: f64,
    ladder_feedback: f64,
    weights: [f64; 4],
    nonlinear: bool,
}

impl Settings {
    pub(crate) fn prepare(
        hz: f64,
        sample_rate: f64,
        resonance: f32,
        response: Response,
        low_high: f32,
    ) -> Result<Self, &'static str> {
        if !hz.is_finite() || hz <= 0.0 {
            return Err("Filter cutoff must be finite and positive");
        }
        if !(0.0..=1.0).contains(&resonance) {
            return Err("Filter resonance must be finite and between 0 and 1");
        }
        if !(0.0..=1.0).contains(&low_high) {
            return Err("Filter low/high mix must be finite and between 0 and 1");
        }
        let high = f64::from(low_high);
        let weights = match response {
            Response::LowHigh => [1.0 - high, 0.0, high, 0.0],
            Response::BandPass => [0.0, 1.0, 0.0, 0.0],
            Response::LowPass24 | Response::ResonantLowPass24 => [0.0, 0.0, 0.0, 1.0],
        };
        let nonlinear = response == Response::ResonantLowPass24;
        let max_feedback = if nonlinear {
            MAX_RESONANT_FEEDBACK
        } else {
            MAX_LADDER_FEEDBACK
        };
        let q = FRAC_1_SQRT_2 * (MAX_Q / FRAC_1_SQRT_2).powf(f64::from(resonance));
        Ok(Self {
            cutoff_hz: hz,
            wheel_depths: Wheels::default(),
            sample_rate,
            damping: q.recip(),
            ladder_feedback: f64::from(resonance) * max_feedback,
            weights,
            nonlinear,
        })
    }

    pub(crate) fn set_cutoff_hz(&mut self, hz: f64) {
        self.cutoff_hz = hz;
    }

    pub(crate) fn with_wheel_depths(mut self, depths: Wheels) -> Self {
        self.wheel_depths = depths;
        self
    }

    pub(crate) fn with_wheels(mut self, wheels: Wheels) -> Self {
        self.cutoff_hz *= wheels.offset(self.wheel_depths).exp2();
        self
    }

    pub(crate) fn with_tracking(mut self, tracking: KeyTracking, note: Note) -> Self {
        self.cutoff_hz *= tracking.octaves(note).exp2();
        self
    }

    fn ladder_seed(self) -> [f64; 4] {
        [if self.nonlinear { 1e-6 } else { 0.0 }, 0.0, 0.0, 0.0]
    }

    fn frequency(self, octaves: f64) -> f64 {
        let hz = (self.cutoff_hz * octaves.exp2()).clamp(20.0, 0.45 * self.sample_rate);
        (PI * hz / self.sample_rate).tan()
    }
}

pub(crate) struct Filter {
    settings: Settings,
    frequency: f64,
    damping: f64,
    target_frequency: f64,
    ladder_feedback: f64,
    ladder_state: [f64; 4],
    weights: [f64; 4],
    frames_to_update: u8,
    band_state: f64,
    low_state: f64,
}

impl Filter {
    pub(crate) fn new(settings: Settings) -> Self {
        let frequency = settings.frequency(0.0);
        Self {
            settings,
            frequency,
            damping: settings.damping,
            target_frequency: frequency,
            ladder_feedback: settings.ladder_feedback,
            ladder_state: settings.ladder_seed(),
            weights: settings.weights,
            frames_to_update: 0,
            band_state: 0.0,
            low_state: 0.0,
        }
    }

    pub(crate) fn configure(&mut self, settings: Settings, offset: f64, silent: bool) {
        self.settings = settings;
        self.target_frequency = settings.frequency(offset);
        self.frames_to_update = 0;
        if silent {
            self.frequency = self.target_frequency;
            self.damping = settings.damping;
            self.weights = settings.weights;
            self.band_state = 0.0;
            self.low_state = 0.0;
            self.ladder_feedback = settings.ladder_feedback;
            self.ladder_state = settings.ladder_seed();
        }
    }

    pub(crate) fn process(
        &mut self,
        input: f64,
        step: f64,
        offset: Option<f64>,
        audio_rate: Option<f64>,
    ) -> f64 {
        if let Some(offset) = offset {
            if self.frames_to_update == 0 {
                self.target_frequency = self.settings.frequency(offset);
                self.frames_to_update = MODULATION_INTERVAL;
            }
            self.frames_to_update -= 1;
        }
        self.frequency += (self.target_frequency - self.frequency) * step;
        self.damping += (self.settings.damping - self.damping) * step;
        for (weight, target) in self.weights.iter_mut().zip(self.settings.weights) {
            *weight += (target - *weight) * step;
        }

        let frequency =
            audio_rate
                .filter(|&octaves| octaves != 0.0)
                .map_or(self.frequency, |octaves| {
                    let angle = self.frequency.atan() * octaves.exp2();
                    angle
                        .clamp(PI * 20.0 / self.settings.sample_rate, PI * 0.45)
                        .tan()
                });
        let [low_gain, band_gain, high_gain, ladder_gain] = self.weights;
        let mut output = 0.0;
        if low_gain + band_gain + high_gain > 0.0 {
            output = self.state_variable(input, frequency, [low_gain, band_gain, high_gain]);
        }
        if ladder_gain > 0.0 {
            self.ladder_feedback += (self.settings.ladder_feedback - self.ladder_feedback) * step;
            output += ladder_gain * self.low_pass_24(input, frequency);
        }
        output
    }

    fn state_variable(
        &mut self,
        input: f64,
        frequency: f64,
        [low_gain, band_gain, high_gain]: [f64; 3],
    ) -> f64 {
        let band = (self.band_state + frequency * (input - self.low_state))
            / (1.0 + frequency * (frequency + self.damping));
        let low = self.low_state + frequency * band;
        self.band_state = 2.0 * band - self.band_state;
        self.low_state = 2.0 * low - self.low_state;
        let high = input - self.damping * band - low;
        low * low_gain + band * band_gain + high * high_gain
    }

    fn low_pass_24(&mut self, input: f64, frequency: f64) -> f64 {
        let gain = frequency / (1.0 + frequency);
        // Solve the four trapezoidal stages and their feedback at the current sample.
        let [a, b, c, d] = self.ladder_state;
        let memory = (1.0 - gain) * (((a * gain + b) * gain + c) * gain + d);
        let feedback = self.ladder_feedback;
        let feedthrough = gain.powi(4);
        let mut sample = (input - feedback * memory) / (1.0 + feedback * feedthrough);
        if self.settings.nonlinear && feedback > 0.0 {
            // Soft-limiting the feedback makes the resonant peak saturate. The
            // implicit equation is monotone, with a unique root in this bracket.
            let mut lower = input - feedback;
            let mut upper = input + feedback;
            for _ in 0..6 {
                let output = feedthrough.mul_add(sample, memory);
                let slope_root = (1.0 + output * output).sqrt();
                let error = sample + feedback * output / slope_root - input;
                if error.abs() < 1e-12 {
                    break;
                }
                if error.is_sign_positive() {
                    upper = sample;
                } else {
                    lower = sample;
                }
                let slope = 1.0 + feedback * feedthrough / slope_root.powi(3);
                let estimate = sample - error / slope;
                sample = if (lower..=upper).contains(&estimate) {
                    estimate
                } else {
                    f64::midpoint(lower, upper)
                };
            }
        }
        for state in &mut self.ladder_state {
            sample = gain * sample + (1.0 - gain) * *state;
            *state = 2.0 * sample - *state;
        }
        if self.settings.nonlinear {
            // Recover low-frequency gain lost to negative feedback.
            sample * (1.0 + 0.8 * feedback)
        } else {
            sample
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{PI, TAU};

    use super::{Filter, KeyTracking, Response};
    use crate::generator::{Note, SampleRate};

    fn response(
        hz: f64,
        cutoff: f64,
        resonance: f32,
        mode: Response,
        blend: f32,
    ) -> Result<f64, &'static str> {
        let sample_rate = SampleRate::new(48_000)?;
        let mut filter = Filter::new(sample_rate.prepare_filter(cutoff, resonance, mode, blend)?);
        let mut energy = 0.0;
        for frame in 0..24_000 {
            let input = (f64::from(frame) * TAU * hz / 48_000.0).sin();
            let value = filter.process(input, 1.0 / 240.0, None, None);
            assert!(value.is_finite());
            if frame >= 12_000 {
                energy += value * value;
            }
        }
        Ok((energy / 12_000.0_f64).sqrt())
    }

    #[test]
    fn low_high_sweeps_to_notch_and_band_pass_selects_the_center() -> Result<(), &'static str> {
        let center = 1000.0;
        let high_pass = |hz| response(hz, center, 0.0, Response::LowHigh, 1.0);
        let notch = |hz| response(hz, center, 0.0, Response::LowHigh, 0.5);
        let band_pass = |hz| response(hz, center, 0.0, Response::BandPass, 0.5);
        assert!(high_pass(8000.0)? > 0.69);
        assert!(high_pass(100.0)? < 0.01);
        assert!(notch(center)? < 1e-9);
        assert!(notch(100.0)? > 0.3 && notch(8000.0)? > 0.3);
        assert!(band_pass(center)? > 0.49);
        assert!(band_pass(100.0)? < 0.1 && band_pass(8000.0)? < 0.1);
        Ok(())
    }

    #[test]
    fn four_pole_response_rolls_off_and_resonates() -> Result<(), &'static str> {
        let low_pass = |hz, resonance| response(hz, 500.0, resonance, Response::LowPass24, 0.0);
        assert!(low_pass(100.0, 0.0)? > 0.64);
        assert!(low_pass(4_000.0, 0.0)? < low_pass(2_000.0, 0.0)? / 12.0);
        assert!(low_pass(500.0, 1.0)? > low_pass(500.0, 0.0)? * 10.0);
        Ok(())
    }

    #[test]
    fn resonant_low_pass_preserves_bass_and_can_ring_without_input() -> Result<(), &'static str> {
        let low_pass =
            |resonance| response(50.0, 1_000.0, resonance, Response::ResonantLowPass24, 0.0);
        assert!(low_pass(0.85)? > low_pass(0.0)? * 0.78);
        for hz in [32_000, 48_000, 96_000] {
            let rate = SampleRate::new(hz)?;
            for cutoff in [110.0, 1_000.0, 10_000.0] {
                let mut filter = Filter::new(rate.prepare_filter(
                    cutoff,
                    1.0,
                    Response::ResonantLowPass24,
                    0.0,
                )?);
                let mut peak = 0.0_f64;
                let mut crossings = 0;
                let mut previous = 0.0_f64;
                for frame in 0..hz * 2 {
                    let input = if frame == 0 { 0.5 } else { 0.0 };
                    let sample = filter.process(input, 1.0 / 240.0, None, None);
                    assert!(sample.is_finite());
                    if frame >= hz {
                        peak = peak.max(sample.abs());
                        if sample > 0.0 && previous <= 0.0 {
                            crossings += 1;
                        }
                    }
                    previous = sample;
                }
                assert!(
                    (0.08..3.5).contains(&peak),
                    "At {hz} Hz, cutoff {cutoff} Hz, peak was {peak}"
                );
                assert!((f64::from(crossings) - cutoff).abs() < cutoff * 0.04);
            }
        }
        Ok(())
    }

    #[test]
    fn tracking_uses_midi_note_offsets_in_half_or_full_octaves() -> Result<(), &'static str> {
        let settings =
            SampleRate::new(48_000)?.prepare_filter(1000.0, 0.0, Response::LowPass24, 0.0)?;
        let note = Note::new(72)?;
        for (mode, expected_hz) in [
            (KeyTracking::Off, 1000.0),
            (KeyTracking::Half, 1000.0 * 2.0_f64.sqrt()),
            (KeyTracking::Full, 2000.0),
        ] {
            let frequency = settings.with_tracking(mode, note).frequency(0.0);
            assert!((frequency - (PI * expected_hz / 48_000.0).tan()).abs() < 1e-12);
        }
        Ok(())
    }

    #[test]
    fn cutoff_updates_apply_the_current_modulation_signal() -> Result<(), &'static str> {
        let rate = SampleRate::new(48_000)?;
        let mut filter = Filter::new(rate.prepare_filter(1_000.0, 0.0, Response::LowHigh, 0.0)?);
        // The wheel raises the base to 2 kHz and the signal supplies another octave.
        filter.configure(
            rate.prepare_filter(2_000.0, 0.0, Response::LowHigh, 0.0)?,
            1.0,
            false,
        );
        assert!((filter.target_frequency - (PI * 4_000.0 / 48_000.0).tan()).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn resonance_boosts_the_cutoff_band_and_tracks_the_cutoff() -> Result<(), &'static str> {
        let low_pass =
            |hz, cutoff, resonance| response(hz, cutoff, resonance, Response::LowHigh, 0.0);
        let neutral = low_pass(500.0, 500.0, 0.0)?;
        let boost = low_pass(500.0, 500.0, 1.0)?;
        assert!((0.49..0.51).contains(&neutral));
        assert!(boost > neutral * 5.0);
        assert!(low_pass(500.0, 2_000.0, 1.0)? < boost / 3.0);
        assert!(low_pass(2_000.0, 2_000.0, 1.0)? > boost * 0.99);
        assert!(low_pass(2_000.0, 500.0, 1.0)? < 0.05);
        assert!(
            SampleRate::new(48_000)?
                .prepare_filter(500.0, f32::NAN, Response::LowHigh, 0.0)
                .is_err()
        );
        Ok(())
    }
}
