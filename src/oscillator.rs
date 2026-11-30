//! Phase-continuous oscillator with `PolyBLEP` edge correction and smooth retuning.
//!
//! `PolyBLEP` suppresses aliasing; it does not remove every aliased component.
//! Reference: <https://faustlibraries.grame.fr/libs/oscillators/#polyblep_saw>.

use std::{f64::consts::TAU, ops::RangeInclusive};

pub(crate) const MAX_GLIDE_MS: f32 = 2000.0;
pub(crate) const TRANSPOSE_RANGE: RangeInclusive<i16> = -30..=30;

pub(crate) const MAX_PITCH_OFFSET_SEMITONES: f32 = 24.0;
pub(crate) const MAX_PULSE_WIDTH_POINTS: f32 = 40.0;
pub(crate) const PULSE_WIDTH_RANGE: RangeInclusive<f32> = 0.01..=0.99;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PulseWidth(f64);

impl Default for PulseWidth {
    fn default() -> Self {
        Self(0.5)
    }
}

impl PulseWidth {
    pub(crate) fn new(width: f32) -> Result<Self, &'static str> {
        if !PULSE_WIDTH_RANGE.contains(&width) {
            return Err("Pulse width must be between 1 and 99%");
        }
        Ok(Self(f64::from(width)))
    }

    pub(crate) fn modulated(self, offset: f64) -> f64 {
        (self.0 + offset).clamp(
            f64::from(*PULSE_WIDTH_RANGE.start()),
            f64::from(*PULSE_WIDTH_RANGE.end()),
        )
    }
}

/// Supported oscillator shapes, independent of presentation or host APIs.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Waveform {
    #[default]
    Sine,
    Saw,
    Pulse,
    SawPulse,
    Combined {
        saw: bool,
        triangle: bool,
        pulse: bool,
    },
}

#[cfg(feature = "desktop")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WaveSwitch {
    Saw,
    Triangle,
    Pulse,
}

#[cfg(feature = "desktop")]
impl WaveSwitch {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Saw => "Saw",
            Self::Triangle => "Triangle",
            Self::Pulse => "Pulse",
        }
    }

    pub(crate) const fn enabled(self, waveform: Waveform) -> bool {
        let Waveform::Combined {
            saw,
            triangle,
            pulse,
        } = waveform
        else {
            return false;
        };
        match self {
            Self::Saw => saw,
            Self::Triangle => triangle,
            Self::Pulse => pulse,
        }
    }

    pub(crate) fn toggle(self, waveform: &mut Waveform) {
        if let Waveform::Combined {
            saw,
            triangle,
            pulse,
        } = waveform
        {
            let value = match self {
                Self::Saw => saw,
                Self::Triangle => triangle,
                Self::Pulse => pulse,
            };
            *value = !*value;
        }
    }
}

impl Waveform {
    #[cfg(feature = "desktop")]
    pub(crate) const COMBINED_SAW: Self = Self::Combined {
        saw: true,
        triangle: false,
        pulse: false,
    };

    #[cfg(test)]
    pub(crate) const BASIC: [Self; 3] = [Self::Sine, Self::Saw, Self::Pulse];

    #[cfg(feature = "desktop")]
    pub(crate) fn preview_sample(self, phase: f64, pulse_width: f32, pulse_mix: f32) -> f64 {
        let weights = self.weights(pulse_mix);
        weighted_sample(weights, phase.fract(), f64::from(pulse_width))
            / weights.iter().sum::<f64>().max(1.0)
    }

    #[cfg(feature = "desktop")]
    pub(crate) const fn has_pulse(self) -> bool {
        matches!(
            self,
            Self::Pulse | Self::SawPulse | Self::Combined { pulse: true, .. }
        )
    }

    fn weights(self, pulse_mix: f32) -> [f64; 4] {
        match self {
            Self::Sine => [1.0, 0.0, 0.0, 0.0],
            Self::Saw => [0.0, 1.0, 0.0, 0.0],
            Self::Pulse => [0.0, 0.0, 1.0, 0.0],
            Self::SawPulse => [0.0, 1.0 - f64::from(pulse_mix), f64::from(pulse_mix), 0.0],
            Self::Combined {
                saw,
                triangle,
                pulse,
            } => [
                0.0,
                f64::from(u8::from(saw)),
                f64::from(u8::from(pulse)),
                f64::from(u8::from(triangle)),
            ],
        }
    }
}

/// Validated oscillator settings. Transpose and fine tune adjust the input pitch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OscillatorSettings {
    pub(crate) waveform: Waveform,
    semitones: i16,
    detune: f32,
    pub(crate) pulse_mix: f32,
}

impl Default for OscillatorSettings {
    fn default() -> Self {
        Self {
            waveform: Waveform::Sine,
            semitones: 0,
            detune: 0.0,
            pulse_mix: 0.5,
        }
    }
}

impl OscillatorSettings {
    pub(crate) fn new(
        waveform: Waveform,
        semitones: i16,
        detune: f32,
        pulse_mix: f32,
    ) -> Result<Self, &'static str> {
        if !(-36..=36).contains(&semitones) {
            return Err("Oscillator tuning must be within three octaves of its input");
        }
        if !detune.is_finite() || !(-50.0..=50.0).contains(&detune) {
            return Err("Detune must be finite and between -50 and 50 cents");
        }
        if !(0.0..=1.0).contains(&pulse_mix) {
            return Err("Oscillator pulse mix must be finite and between 0 and 1");
        }
        Ok(Self {
            waveform,
            semitones,
            detune,
            pulse_mix,
        })
    }

    pub(crate) const fn semitones(self) -> i16 {
        self.semitones
    }
    pub(crate) const fn detune(self) -> f32 {
        self.detune
    }

    pub(crate) fn frequency(self, base: f64) -> f64 {
        base * semitone_ratio(f64::from(self.semitones) + f64::from(self.detune) / 100.0)
    }
}

pub(crate) fn semitone_ratio(semitones: f64) -> f64 {
    (semitones / 12.0).exp2()
}

/// One phase accumulator and one authoritative implementation per waveform.
#[cfg_attr(test, derive(Clone))]
pub(crate) struct Oscillator {
    phase: f64,
    edge_tail: Option<f64>,
    pulse_width: f64,
    increment: f64,
    target_increment: f64,
    weights: [f64; 4],
    targets: [f64; 4],
    ramp_samples: u32,
    shape_remaining: u32,
    pitch_remaining: f64,
    sample_rate: f64,
}

impl Oscillator {
    pub(crate) fn new(sample_rate: u32) -> Self {
        Self {
            phase: 0.0,
            edge_tail: Some(0.0),
            pulse_width: 0.5,
            increment: 0.0,
            target_increment: 0.0,
            weights: Waveform::Sine.weights(0.5),
            targets: Waveform::Sine.weights(0.5),
            ramp_samples: sample_rate / 200,
            shape_remaining: 0,
            pitch_remaining: 0.0,
            sample_rate: f64::from(sample_rate),
        }
    }

    /// Start from silence at the requested pitch and phase.
    pub(crate) fn start(
        &mut self,
        frequency: f64,
        waveform: Waveform,
        start_phase_turns: f64,
        pulse_mix: f32,
    ) {
        self.phase = start_phase_turns.fract();
        self.increment = frequency / self.sample_rate;
        self.target_increment = self.increment;
        self.weights = waveform.weights(pulse_mix);
        self.targets = self.weights;
        self.shape_remaining = 0;
        self.pitch_remaining = 0.0;
        self.edge_tail = None;
    }

    /// Smooth pitch and waveform changes independently while preserving phase.
    pub(crate) fn retune(
        &mut self,
        frequency: f64,
        waveform: Waveform,
        pulse_mix: f32,
        glide_ms: f32,
    ) {
        let target_increment = frequency / self.sample_rate;
        if target_increment.to_bits() != self.target_increment.to_bits() {
            self.target_increment = target_increment;
            self.pitch_remaining = (f64::from(glide_ms) * self.sample_rate / 1000.0)
                .round()
                .max(f64::from(self.ramp_samples));
        }
        let weights = waveform.weights(pulse_mix);
        if weights.map(f64::to_bits) != self.targets.map(f64::to_bits) {
            self.targets = weights;
            self.shape_remaining = self.ramp_samples;
        }
    }

    pub(crate) fn sweep_to(&mut self, frequency: f64) {
        self.increment = frequency / self.sample_rate;
        self.target_increment = self.increment;
        self.pitch_remaining = 0.0;
    }

    pub(crate) fn set_pulse_width(&mut self, width: f64) {
        self.pulse_width = width;
    }

    #[cfg(test)]
    fn next_sample(&mut self) -> f64 {
        self.render(None, 1.0).0
    }

    /// Render a sample and report a completed cycle's time within it.
    /// An incoming sync event resets phase to zero at that fraction of the sample.
    pub(crate) fn render(&mut self, sync: Option<f64>, pitch_ratio: f64) -> (f64, Option<f64>) {
        if self.pitch_remaining > 0.0 {
            self.increment += (self.target_increment - self.increment) / self.pitch_remaining;
            self.pitch_remaining -= 1.0;
        }
        if self.shape_remaining > 0 {
            for (weight, target) in self.weights.iter_mut().zip(self.targets) {
                *weight += (target - *weight) / f64::from(self.shape_remaining);
            }
            self.shape_remaining -= 1;
        }
        let increment = (self.increment * pitch_ratio).min(0.5 - f64::EPSILON);
        let sample = self.sample(self.phase);
        let mut correction = EdgeCorrection {
            current: self
                .edge_tail
                .unwrap_or_else(|| self.start_edge_tail(increment)),
            next: 0.0,
        };
        let (mut end, cycle) = self.advance(increment, self.phase, 0.0, sync, &mut correction);
        if let Some(time) = sync {
            let before_reset = end.next_down().rem_euclid(1.0);
            correction.add(self.sample(0.0) - self.sample(before_reset), time);
            // The oscillator finishes this sample at its own rate after resetting.
            (end, _) = self.advance(increment, 0.0, time, None, &mut correction);
        }
        self.phase = end.fract();
        self.edge_tail = Some(correction.next);
        (sample + correction.current, cycle)
    }

    fn sample(&self, phase: f64) -> f64 {
        weighted_sample(self.weights, phase, self.pulse_width)
    }

    fn edge_heights(&self) -> (f64, f64) {
        let [_, saw, pulse, _] = self.weights;
        let rise = pulse / self.pulse_width.max(1.0 - self.pulse_width);
        (-2.0 * saw + rise, -rise)
    }

    fn start_edge_tail(&self, increment: f64) -> f64 {
        // Pulse width may change between note start and the first sample.
        let (wrap, fall) = self.edge_heights();
        let since_wrap = self.phase / increment;
        let since_fall = (self.phase + 1.0 - self.pulse_width).fract() / increment;
        EdgeCorrection::after(wrap, since_wrap) + EdgeCorrection::after(fall, since_fall)
    }

    fn advance(
        &self,
        increment: f64,
        phase: f64,
        from: f64,
        reset: Option<f64>,
        correction: &mut EdgeCorrection,
    ) -> (f64, Option<f64>) {
        let to = reset.unwrap_or(1.0);
        let end = increment.mul_add(to - from, phase);
        // A coincident natural edge is part of the reset jump.
        let last = if reset.is_some() {
            end.next_down()
        } else {
            end
        };
        let (wrap, fall) = self.edge_heights();
        let cycle = (last >= 1.0).then(|| from + (1.0 - phase) / increment);
        if let Some(time) = cycle {
            correction.add(wrap, time);
        }
        if fall != 0.0 {
            for edge in [self.pulse_width, 1.0 + self.pulse_width] {
                if phase < edge && last >= edge {
                    correction.add(fall, from + (edge - phase) / increment);
                }
            }
        }
        (end, cycle)
    }
}

fn weighted_sample([sine, saw, pulse, triangle]: [f64; 4], phase: f64, width: f64) -> f64 {
    let mut sample = saw * (2.0 * phase - 1.0);
    if sine > 0.0 {
        sample += sine * (TAU * phase).sin();
    }
    if pulse > 0.0 {
        let value = if phase < width { 1.0 } else { -1.0 };
        // Remove the duty-cycle DC component and keep unity peak headroom.
        let mean = 2.0 * width - 1.0;
        sample += pulse * (value - mean) / (2.0 * width.max(1.0 - width));
    }
    if triangle > 0.0 {
        sample += triangle * (1.0 - 4.0 * (phase - 0.5).abs());
    }
    sample
}

/// The two samples of a `PolyBLEP` correction around a waveform jump.
struct EdgeCorrection {
    current: f64,
    next: f64,
}

impl EdgeCorrection {
    fn add(&mut self, jump: f64, time: f64) {
        self.current += 0.5 * jump * (1.0 - time).powi(2);
        self.next += Self::after(jump, 1.0 - time);
    }

    fn after(jump: f64, time_since_edge: f64) -> f64 {
        -0.5 * jump * (1.0 - time_since_edge).max(0.0).powi(2)
    }
}

#[cfg(test)]
mod tests {
    use super::{Oscillator, OscillatorSettings, Waveform};
    use std::f64::consts::TAU;

    #[test]
    fn portamento_has_its_own_duration_and_preserves_the_oscillator_phase() {
        let mut oscillator = Oscillator::new(48_000);
        oscillator.start(220.0, Waveform::Sine, 0.25, 0.5);
        oscillator.retune(880.0, Waveform::Saw, 0.5, 80.0);
        assert_eq!(oscillator.phase.to_bits(), 0.25_f64.to_bits());
        for _ in 0..1920 {
            oscillator.next_sample();
        }
        assert!((oscillator.increment * 48_000.0 - 550.0).abs() < 1e-9);
        assert_eq!(
            oscillator.weights.map(f64::to_bits),
            [0.0_f64, 1.0, 0.0, 0.0].map(f64::to_bits)
        );
        for _ in 0..1920 {
            oscillator.next_sample();
        }
        assert!((oscillator.increment * 48_000.0 - 880.0).abs() < 1e-9);
    }

    #[test]
    fn a_mixed_waveform_uses_the_same_phase_and_edges_as_its_components() {
        let voice = |shape, mix| {
            let mut oscillator = Oscillator::new(48_000);
            oscillator.set_pulse_width(0.3);
            oscillator.start(440.0, shape, 0.0, mix);
            oscillator
        };
        let (mut saw, mut pulse, mut mixed) = (
            voice(Waveform::Saw, 0.5),
            voice(Waveform::Pulse, 0.5),
            voice(Waveform::SawPulse, 0.25),
        );
        for _ in 0..4000 {
            let expected = 0.75 * saw.next_sample() + 0.25 * pulse.next_sample();
            assert!((mixed.next_sample() - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn combined_waves_share_phase_and_all_switches_off_is_silent() {
        let voice = |shape| {
            let mut oscillator = Oscillator::new(48_000);
            oscillator.start(440.0, shape, 0.0, 0.5);
            oscillator
        };
        let mut saw = voice(Waveform::Saw);
        let mut triangle = voice(Waveform::Combined {
            saw: false,
            triangle: true,
            pulse: false,
        });
        let mut pulse = voice(Waveform::Pulse);
        let mut all = voice(Waveform::Combined {
            saw: true,
            triangle: true,
            pulse: true,
        });
        let mut off = voice(Waveform::Combined {
            saw: false,
            triangle: false,
            pulse: false,
        });
        for _ in 0..4_000 {
            let expected = saw.next_sample() + triangle.next_sample() + pulse.next_sample();
            assert!((all.next_sample() - expected).abs() < 1e-12);
            assert!(off.next_sample().abs() < f64::EPSILON);
        }
    }

    #[test]
    fn hard_sync_resets_phase_at_the_source_wrap_within_a_sample() {
        let mut driver = Oscillator::new(48_000);
        driver.start(12_000.0, Waveform::Sine, 0.875, 0.5);
        let (_, cycle) = driver.render(None, 1.0);
        assert_eq!(cycle.map(f64::to_bits), Some(0.5_f64.to_bits()));

        let mut target = Oscillator::new(48_000);
        target.start(6_000.0, Waveform::Saw, 0.25, 0.5);
        let (sample, natural_cycle) = target.render(cycle, 1.0);
        assert!(natural_cycle.is_none());
        assert!((sample - (-0.578_125)).abs() < 1e-12);
        // At 6000 Hz, half a sample advances the restarted oscillator by 1/16 turn.
        assert!((target.phase - 0.0625).abs() < f64::EPSILON);
        assert!((target.next_sample() - (-0.796_875)).abs() < 1e-12);
    }

    #[test]
    fn pulse_width_changes_duty_cycle_and_preserves_pitch() {
        for (width, expected_high) in [(0.25, 25), (0.5, 50), (0.75, 75)] {
            let mut oscillator = Oscillator::new(48_000);
            oscillator.start(480.0, Waveform::Pulse, 0.0, 0.5);
            oscillator.set_pulse_width(width);
            let mut sum = 0.0;
            let mut high = 0_i32;
            let mut rising_edges = 0;
            let mut previous = 0.0;
            for _ in 0..1000 {
                let sample = oscillator.next_sample();
                sum += sample;
                if sample > 0.0 {
                    high += 1;
                    rising_edges += i32::from(previous <= 0.0);
                }
                assert!(sample.abs() <= 1.000_001);
                previous = sample;
            }
            assert_eq!(rising_edges, 10);
            assert!((high - 10 * expected_high).abs() <= 10);
            assert!(sum.abs() < 1e-9);
        }
    }

    #[test]
    fn tuning_is_relative_and_invalid_parameters_are_rejected() -> Result<(), &'static str> {
        for semitones in [-37, 37] {
            assert!(OscillatorSettings::new(Waveform::Sine, semitones, 0.0, 0.5).is_err());
        }
        for detune in [f32::NAN, f32::INFINITY, -51.0, 51.0] {
            assert!(OscillatorSettings::new(Waveform::Sine, 0, detune, 0.5).is_err());
        }
        assert!(
            (OscillatorSettings::new(Waveform::Sine, 12, 0.0, 0.5)?.frequency(440.0) - 880.0).abs()
                < 1e-10
        );
        assert!(
            (OscillatorSettings::new(Waveform::Sine, -12, 0.0, 0.5)?.frequency(440.0) - 220.0)
                .abs()
                < 1e-10
        );
        assert!(
            (OscillatorSettings::new(Waveform::Sine, 0, 50.0, 0.5)?.frequency(440.0)
                - 452.892_984_123)
                .abs()
                < 1e-8
        );
        Ok(())
    }

    #[test]
    fn all_waveforms_have_expected_pitch_and_bounds_at_multiple_rates() {
        for rate in [32_000, 44_100, 48_000, 96_000] {
            for waveform in Waveform::BASIC {
                let mut oscillator = Oscillator::new(rate);
                oscillator.start(440.0, waveform, 0.0, 0.5);
                let mut previous = oscillator.next_sample();
                let mut crossings = 0;
                let mut energy = 0.0;
                for _ in 0..rate {
                    let sample = oscillator.next_sample();
                    assert!(sample.is_finite() && sample.abs() <= 1.000_001);
                    if previous <= 0.0 && sample > 0.0 {
                        crossings += 1;
                    }
                    energy += sample * sample;
                    previous = sample;
                }
                assert!((439..=441).contains(&crossings), "{waveform:?} at {rate}");
                assert!(energy / f64::from(rate) > 0.2);
            }
        }
    }

    fn amplitude(samples: &[f64], bin: u32) -> f64 {
        let mut real = 0.0;
        let mut imaginary = 0.0;
        for (position, &sample) in (0_u32..).zip(samples) {
            let angle = TAU * f64::from(bin) * f64::from(position) / 4096.0;
            real += sample * angle.cos();
            imaginary -= sample * angle.sin();
        }
        real.hypot(imaginary) / 2048.0
    }

    #[test]
    fn polyblep_reduces_folded_third_harmonic_against_naive_waveforms() {
        // Coherent bin 997: its third harmonic folds into bin 1105.
        // No windowing or spectral leakage is needed for this exact-bin comparison.
        for rate in [44_100, 48_000, 96_000] {
            for waveform in [Waveform::Saw, Waveform::Pulse] {
                let increment = 997.0 / 4096.0;
                let mut oscillator = Oscillator::new(rate);
                oscillator.start(increment * f64::from(rate), waveform, 0.0, 0.5);
                let corrected: Vec<_> = (0..4096).map(|_| oscillator.next_sample()).collect();
                let naive: Vec<_> = (0..4096)
                    .map(|position| {
                        let phase = (f64::from(position) * increment).fract();
                        match waveform {
                            Waveform::Saw => 2.0 * phase - 1.0,
                            Waveform::Pulse => {
                                if phase < 0.5 {
                                    1.0
                                } else {
                                    -1.0
                                }
                            }
                            Waveform::Sine | Waveform::SawPulse | Waveform::Combined { .. } => {
                                unreachable!("Test uses saw and pulse")
                            }
                        }
                    })
                    .collect();
                assert!(
                    amplitude(&corrected, 1105) < amplitude(&naive, 1105) * 0.4,
                    "{waveform:?} alias suppression at {rate}"
                );
                assert!(
                    amplitude(&corrected, 997) > 0.3,
                    "fundamental must remain audible"
                );
            }
        }
    }

    #[test]
    fn rapid_shape_and_pitch_changes_remain_bounded_and_converge() {
        let mut oscillator = Oscillator::new(48_000);
        oscillator.start(220.0, Waveform::Sine, 0.0, 0.5);
        for waveform in [Waveform::Saw, Waveform::Pulse, Waveform::Sine] {
            // Compare the switch against the unswitched voice at the same phase;
            // a square wave's ordinary edges must not be mistaken for switch clicks.
            let mut baseline = oscillator.clone();
            let unchanged = baseline.next_sample();
            oscillator.retune(440.0, waveform, 0.5, 0.0);
            assert!((oscillator.next_sample() - unchanged).abs() < 0.02);
            for _ in 0..59 {
                assert!(oscillator.next_sample().abs() <= 1.000_001);
            }
        }
        oscillator.retune(880.0, Waveform::Sine, 0.5, 0.0);
        for _ in 0..240 {
            oscillator.next_sample();
        }
        let mut previous = oscillator.next_sample();
        let mut crossings = 0;
        for _ in 0..48_000 {
            let sample = oscillator.next_sample();
            if previous <= 0.0 && sample > 0.0 {
                crossings += 1;
            }
            assert!((sample - previous).abs() < 0.12);
            previous = sample;
        }
        assert!((879..=881).contains(&crossings));
    }
}
