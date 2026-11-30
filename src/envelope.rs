//! Sample-based ADSR with live release and sustain edits.

const SMOOTHING_MS: f32 = 5.0;
const CURVE_STEEPNESS: f64 = 4.0;
const GAIN_SMOOTHING_SECONDS: f64 = 0.000_2;
const SILENT_GAIN: f64 = 1e-8;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Curve {
    #[default]
    Linear,
    Exponential,
}

#[cfg(feature = "desktop")]
impl Curve {
    pub(crate) fn progress(self, fraction: f64) -> f64 {
        match self {
            Self::Linear => fraction,
            Self::Exponential => {
                (-CURVE_STEEPNESS * fraction).exp_m1() / (-CURVE_STEEPNESS).exp_m1()
            }
        }
    }
}

/// Finite ADSR parameters in milliseconds and normalized sustain amplitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EnvelopeSettings {
    attack_ms: f32,
    decay_ms: f32,
    sustain: f32,
    release_ms: f32,
    pub(crate) curve: Curve,
    pub(crate) one_shot: bool,
}

impl Default for EnvelopeSettings {
    fn default() -> Self {
        Self {
            attack_ms: 10.0,
            decay_ms: 200.0,
            sustain: 0.75,
            release_ms: 350.0,
            curve: Curve::Linear,
            one_shot: false,
        }
    }
}

impl EnvelopeSettings {
    pub(crate) fn new(
        attack_ms: f32,
        decay_ms: f32,
        sustain: f32,
        release_ms: f32,
    ) -> Result<Self, &'static str> {
        for (value, maximum) in [
            (attack_ms, 5_000.0),
            (decay_ms, 5_000.0),
            (release_ms, 10_000.0),
        ] {
            if !value.is_finite() || !(1.0..=maximum).contains(&value) {
                return Err(
                    "Envelope times must be finite: attack/decay 1–5000 ms, release 1–10000 ms",
                );
            }
        }
        if !sustain.is_finite() || !(0.0..=1.0).contains(&sustain) {
            return Err("Envelope sustain must be finite and between 0 and 1");
        }
        Ok(Self {
            attack_ms,
            decay_ms,
            sustain,
            release_ms,
            curve: Curve::Linear,
            one_shot: false,
        })
    }

    pub(crate) fn with_curve(mut self, curve: Curve) -> Self {
        self.curve = curve;
        self
    }

    pub(crate) fn with_one_shot(mut self, one_shot: bool) -> Self {
        self.one_shot = one_shot;
        self
    }

    pub(crate) const fn attack_ms(self) -> f32 {
        self.attack_ms
    }
    pub(crate) const fn decay_ms(self) -> f32 {
        self.decay_ms
    }
    pub(crate) const fn sustain(self) -> f32 {
        self.sustain
    }
    pub(crate) const fn release_ms(self) -> f32 {
        self.release_ms
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// An exclusively owned envelope. Attack and decay durations latch on stage entry.
pub(crate) struct Envelope {
    settings: EnvelopeSettings,
    sample_rate: f64,
    stage: Stage,
    value: f64,
    release_start: f64,
    one_shot: bool,
    segment_frames: f64,
    step: f64,
    step_ratio: f64,
    target: f64,
    remaining: f64,
}

impl Envelope {
    /// The owning generator supplies an already validated sample rate.
    pub(crate) fn new(sample_rate: u32) -> Self {
        Self {
            settings: EnvelopeSettings::default(),
            sample_rate: f64::from(sample_rate),
            stage: Stage::Idle,
            value: 0.0,
            release_start: 0.0,
            one_shot: false,
            segment_frames: 0.0,
            step: 0.0,
            step_ratio: 1.0,
            target: 0.0,
            remaining: 0.0,
        }
    }

    pub(crate) fn configure(&mut self, settings: EnvelopeSettings) {
        match self.stage {
            Stage::Sustain if settings.sustain.to_bits() != self.settings.sustain.to_bits() => {
                self.segment(Stage::Sustain, f64::from(settings.sustain), SMOOTHING_MS);
            }
            Stage::Release
                if settings.release_ms.to_bits() != self.settings.release_ms.to_bits()
                    || settings.curve != self.settings.curve =>
            {
                let fraction_left = if self.settings.curve == Curve::Linear {
                    self.value / self.release_start
                } else {
                    self.remaining / self.segment_frames
                };
                let frames_left = (self.frames(settings.release_ms) * fraction_left).ceil();
                // Keep rapid edits continuous without extending a tail that's nearly silent.
                let frames_left = frames_left.max(self.frames(SMOOTHING_MS).min(self.remaining));
                if settings.curve == self.settings.curve {
                    self.segment_frames = self.frames(settings.release_ms).max(frames_left);
                } else {
                    self.release_start = self.value;
                    self.segment_frames = frames_left;
                }
                self.start_ramp(frames_left, settings.curve);
            }
            _ => {}
        }
        self.settings = settings;
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.stage == Stage::Idle
    }

    pub(crate) fn set_gate(&mut self, open: bool) {
        if open {
            self.gate_on();
        } else if !self.one_shot {
            self.gate_off();
        }
    }

    fn gate_on(&mut self) {
        self.one_shot = self.settings.one_shot;
        self.segment(Stage::Attack, 1.0, self.settings.attack_ms);
    }

    fn gate_off(&mut self) {
        if self.value == 0.0 {
            self.stage = Stage::Idle;
            self.remaining = 0.0;
        } else {
            self.release_start = self.value;
            self.segment(Stage::Release, 0.0, self.settings.release_ms);
        }
    }

    fn segment(&mut self, stage: Stage, target: f64, milliseconds: f32) {
        self.stage = stage;
        self.target = target;
        self.segment_frames = self.frames(milliseconds);
        let curve = if matches!(stage, Stage::Decay | Stage::Release) {
            self.settings.curve
        } else {
            Curve::Linear
        };
        self.start_ramp(self.segment_frames, curve);
    }

    fn start_ramp(&mut self, frames: f64, curve: Curve) {
        self.remaining = frames;
        self.step_ratio = 1.0;
        if curve == Curve::Exponential && frames > 0.0 {
            let exponent = -CURVE_STEEPNESS / frames;
            self.step_ratio = exponent.exp();
            self.step =
                (self.target - self.value) * exponent.exp_m1() / (-CURVE_STEEPNESS).exp_m1();
        }
    }

    fn frames(&self, milliseconds: f32) -> f64 {
        // Validated bounds keep this integer-valued f64 exactly representable.
        // Multiplication before division avoids unnecessary rounding for whole ms.
        (f64::from(milliseconds) * self.sample_rate / 1000.0).ceil()
    }

    pub(crate) fn next_sample(&mut self) -> f64 {
        if self.remaining > 0.0 {
            if self.step_ratio < 1.0 {
                self.value += self.step;
                self.step *= self.step_ratio;
            } else {
                self.value += (self.target - self.value) / self.remaining;
            }
            self.remaining -= 1.0;
            if self.remaining == 0.0 {
                self.value = self.target;
                match self.stage {
                    Stage::Attack => self.segment(
                        Stage::Decay,
                        if self.one_shot {
                            0.0
                        } else {
                            f64::from(self.settings.sustain)
                        },
                        self.settings.decay_ms,
                    ),
                    Stage::Decay if self.one_shot => self.stage = Stage::Idle,
                    Stage::Decay => {
                        self.segment(
                            Stage::Sustain,
                            f64::from(self.settings.sustain),
                            SMOOTHING_MS,
                        );
                    }
                    Stage::Release => self.stage = Stage::Idle,
                    Stage::Sustain | Stage::Idle => {}
                }
            }
        }
        self.value
    }
}

/// Applies the ADSR to audio through two cascaded, sample-rate-independent one-pole smoothers.
pub(crate) struct AmplitudeEnvelope {
    envelope: Envelope,
    coefficient: f64,
    smoothed_target: f64,
    gain: f64,
}

impl AmplitudeEnvelope {
    pub(crate) fn new(sample_rate: u32) -> Self {
        Self {
            envelope: Envelope::new(sample_rate),
            coefficient: -(-1.0 / (f64::from(sample_rate) * GAIN_SMOOTHING_SECONDS)).exp_m1(),
            smoothed_target: 0.0,
            gain: 0.0,
        }
    }

    pub(crate) fn configure(&mut self, settings: EnvelopeSettings) {
        self.envelope.configure(settings);
    }

    pub(crate) fn set_gate(&mut self, open: bool) {
        self.envelope.set_gate(open);
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.envelope.is_idle() && self.gain == 0.0
    }

    pub(crate) fn next_sample(&mut self) -> f64 {
        let target = self.envelope.next_sample();
        self.smoothed_target += self.coefficient * (target - self.smoothed_target);
        self.gain += self.coefficient * (self.smoothed_target - self.gain);
        // Finish the smoothing tail below -160 dB so the voice can be recycled.
        if self.envelope.is_idle() && self.gain <= SILENT_GAIN {
            self.smoothed_target = 0.0;
            self.gain = 0.0;
        }
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::{Envelope, EnvelopeSettings};

    fn advance(envelope: &mut Envelope, frames: u32) -> f64 {
        let mut value = 0.0;
        for _ in 0..frames {
            value = envelope.next_sample();
        }
        value
    }

    #[test]
    fn exponential_decay_and_release_keep_the_authored_time() -> Result<(), &'static str> {
        let mut envelope = Envelope::new(48_000);
        envelope.configure(
            EnvelopeSettings::new(5.0, 100.0, 0.25, 150.0)?.with_curve(super::Curve::Exponential),
        );
        envelope.set_gate(true);
        assert!((advance(&mut envelope, 240) - 1.0).abs() < 1e-12);
        assert!(advance(&mut envelope, 2_400) < 0.38);
        assert!((advance(&mut envelope, 2_400) - 0.25).abs() < 1e-12);
        envelope.set_gate(false);
        let level = advance(&mut envelope, 1800);
        assert!((0.08..0.10).contains(&level));
        envelope.configure(
            EnvelopeSettings::new(5.0, 100.0, 0.25, 1.0)?.with_curve(super::Curve::Exponential),
        );
        assert!((envelope.next_sample() - level).abs() < 0.002);
        assert!(advance(&mut envelope, 239).abs() < 1e-12);
        assert!(envelope.is_idle());
        Ok(())
    }

    #[test]
    fn invalid_and_nonfinite_envelope_values_are_rejected() {
        for bad in [0.0, -1.0, 5_001.0, f32::NAN, f32::INFINITY] {
            assert!(EnvelopeSettings::new(bad, 20.0, 0.5, 40.0).is_err());
            assert!(EnvelopeSettings::new(10.0, bad, 0.5, 40.0).is_err());
        }
        for bad in [0.0, -1.0, 10_001.0, f32::NAN, f32::INFINITY] {
            assert!(EnvelopeSettings::new(10.0, 20.0, 0.5, bad).is_err());
        }
        for bad in [-0.1, 1.1, f32::NAN, f32::INFINITY] {
            assert!(EnvelopeSettings::new(10.0, 20.0, bad, 40.0).is_err());
        }
    }

    #[test]
    fn stages_have_authored_duration_and_sustain_at_multiple_rates() -> Result<(), &'static str> {
        for rate in [32_000, 44_100, 48_000, 96_000, 384_000] {
            let mut envelope = Envelope::new(rate);
            envelope.configure(EnvelopeSettings::new(10.0, 20.0, 0.25, 40.0)?);
            assert!(envelope.is_idle());
            envelope.gate_on();
            assert!(advance(&mut envelope, rate / 100 - 1) < 1.0);
            assert!((envelope.next_sample() - 1.0).abs() < 1e-12);
            assert!(advance(&mut envelope, rate / 50 - 1) > 0.25);
            assert!((envelope.next_sample() - 0.25).abs() < 1e-12);
            assert!((0..1000).all(|_| (envelope.next_sample() - 0.25).abs() < 1e-12));
            envelope.gate_off();
            assert!(advance(&mut envelope, rate / 25 - 1) > 0.0);
            assert!(envelope.next_sample().abs() < f64::EPSILON);
            assert!(envelope.is_idle());
            assert!((0..1000).all(|_| envelope.next_sample().abs() < f64::EPSILON));
        }
        Ok(())
    }

    #[test]
    fn release_from_attack_decay_or_sustain_is_continuous() -> Result<(), &'static str> {
        for frames in [240, 960, 2000] {
            let mut envelope = Envelope::new(48_000);
            envelope.configure(EnvelopeSettings::new(10.0, 20.0, 0.25, 40.0)?);
            envelope.gate_on();
            let current = advance(&mut envelope, frames);
            envelope.gate_off();
            let first = envelope.next_sample();
            assert!(first <= current && current - first < 0.001);
            let mut previous = first;
            for _ in 1..1920 {
                let value = envelope.next_sample();
                assert!(value <= previous && value >= 0.0);
                previous = value;
            }
            assert!(previous.abs() < f64::EPSILON);
        }
        Ok(())
    }

    #[test]
    fn turning_release_to_minimum_fades_the_current_tail() -> Result<(), &'static str> {
        for rate in [32_000, 48_000, 96_000] {
            let mut envelope = Envelope::new(rate);
            let settings = EnvelopeSettings::new(1.0, 1.0, 0.75, 10_000.0)?;
            envelope.configure(settings);
            envelope.gate_on();
            advance(&mut envelope, rate / 100);
            envelope.gate_off();
            let mut previous = advance(&mut envelope, rate / 2);

            envelope.configure(EnvelopeSettings {
                release_ms: 1.0,
                ..settings
            });
            for _ in 0..rate / 200 {
                let sample = envelope.next_sample();
                assert!(sample <= previous && previous - sample < 0.005);
                previous = sample;
            }
            assert!(envelope.is_idle());
            envelope.configure(settings);
            assert!(envelope.next_sample().abs() < f64::EPSILON);
        }
        Ok(())
    }

    #[test]
    fn editing_release_preserves_progress_and_unrelated_edits_leave_it_alone()
    -> Result<(), &'static str> {
        let mut envelope = Envelope::new(48_000);
        let settings = EnvelopeSettings::new(1.0, 1.0, 1.0, 100.0)?;
        envelope.configure(settings);
        envelope.gate_on();
        advance(&mut envelope, 480);
        envelope.gate_off();
        let halfway = advance(&mut envelope, 2_400);
        assert!((halfway - 0.5).abs() < 1e-12);

        let shorter = EnvelopeSettings {
            release_ms: 40.0,
            ..settings
        };
        envelope.configure(shorter);
        assert!(advance(&mut envelope, 959) > 0.0);
        envelope.configure(EnvelopeSettings {
            sustain: 0.25,
            ..shorter
        });
        // Roundoff at the edit can round the remaining time up by one frame.
        assert!(advance(&mut envelope, 2).abs() < f64::EPSILON);
        assert!(envelope.is_idle());
        Ok(())
    }

    #[test]
    fn retrigger_from_release_attacks_from_current_level() -> Result<(), &'static str> {
        let mut envelope = Envelope::new(48_000);
        envelope.configure(EnvelopeSettings::new(10.0, 20.0, 0.5, 40.0)?);
        envelope.gate_on();
        advance(&mut envelope, 1920);
        envelope.gate_off();
        let current = advance(&mut envelope, 480);
        envelope.gate_on();
        let first = envelope.next_sample();
        assert!(first >= current && first - current < 0.003);
        assert!((advance(&mut envelope, 479) - 1.0).abs() < 1e-12);
        Ok(())
    }

    #[test]
    fn time_edits_latch_next_stage_and_sustain_edits_ramp() -> Result<(), &'static str> {
        let mut envelope = Envelope::new(48_000);
        envelope.configure(EnvelopeSettings::new(10.0, 20.0, 0.5, 40.0)?);
        envelope.gate_on();
        advance(&mut envelope, 240);
        envelope.configure(EnvelopeSettings::new(1000.0, 30.0, 0.6, 50.0)?);
        assert!((advance(&mut envelope, 240) - 1.0).abs() < 1e-12);
        advance(&mut envelope, 720);
        envelope.configure(EnvelopeSettings::new(1000.0, 30.0, 0.2, 50.0)?);
        assert!((advance(&mut envelope, 720) - 0.6).abs() < 1e-7);
        let first = envelope.next_sample();
        assert!(first > 0.59 && first < 0.6);
        assert!((advance(&mut envelope, 239) - 0.2).abs() < 1e-7);
        envelope.configure(EnvelopeSettings::new(1000.0, 30.0, 0.9, 50.0)?);
        assert!(envelope.next_sample() < 0.21);
        assert!((advance(&mut envelope, 239) - 0.9).abs() < 1e-7);
        envelope.gate_off();
        assert!(advance(&mut envelope, 2399) > 0.0);
        assert!(envelope.next_sample().abs() < f64::EPSILON);
        Ok(())
    }

    #[test]
    fn zero_sustain_and_release_before_first_sample_finish_in_silence() -> Result<(), &'static str>
    {
        let mut envelope = Envelope::new(48_000);
        envelope.gate_on();
        envelope.gate_off();
        assert!(envelope.is_idle());
        envelope.configure(EnvelopeSettings::new(1.0, 1.0, 0.0, 1.0)?);
        envelope.gate_on();
        assert!(advance(&mut envelope, 96).abs() < f64::EPSILON);
        envelope.gate_off();
        assert!(envelope.is_idle());
        Ok(())
    }
}
