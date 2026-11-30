//! Authored module parameter values and their unit conversions.
use crate::{
    filter::{KeyTracking, Response},
    lfo::{MAX_RATE_HZ, MIN_RATE_HZ, Shape, WIDE_RATE_HZ},
    oscillator::Waveform,
};
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OscillatorParameters {
    pub(crate) shape: Waveform,
    pub(crate) pitch: f32,
    pub(crate) phase: f32,
    pub(crate) sync_enabled: bool,
    pub(crate) detune: f32,
    pub(crate) transpose: i16,
    pub(crate) pulse_width: f32,
    pub(crate) pulse_mix: f32,
    pub(crate) level: f32,
}

impl Default for OscillatorParameters {
    fn default() -> Self {
        Self {
            shape: Waveform::Sine,
            pitch: (440.0_f32 / 20.0).log10() / 2.0,
            phase: 0.5,
            sync_enabled: true,
            detune: 0.0,
            transpose: 0,
            pulse_width: 0.5,
            pulse_mix: 0.5,
            level: 0.8,
        }
    }
}

impl OscillatorParameters {
    pub(crate) fn pitch_hz(self) -> f32 {
        20.0 * 100.0_f32.powf(self.pitch)
    }

    pub(crate) fn level_db(self) -> f32 {
        -60.0 + self.level * 60.0
    }
}
const MIN_HZ: f32 = 20.0;
const MAX_HZ: f32 = 20_000.0;
const DEFAULT_HZ: f32 = 1200.0;
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FilterParameters {
    pub(crate) cutoff: f32,
    pub(crate) resonance: f32,
    pub(crate) response: Response,
    #[serde(default, skip_serializing_if = "tracking_off")]
    pub(crate) tracking: KeyTracking,
    pub(crate) low_high: f32,
}

impl Default for FilterParameters {
    fn default() -> Self {
        Self {
            cutoff: (DEFAULT_HZ / MIN_HZ).log10() / (MAX_HZ / MIN_HZ).log10(),
            resonance: 0.0,
            response: Response::LowHigh,
            tracking: KeyTracking::Off,
            low_high: 0.0,
        }
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde passes field values by reference."
)]
const fn tracking_off(tracking: &KeyTracking) -> bool {
    matches!(tracking, KeyTracking::Off)
}

impl FilterParameters {
    pub(crate) fn cutoff_hz(self) -> f64 {
        f64::from(MIN_HZ) * f64::from(MAX_HZ / MIN_HZ).powf(f64::from(self.cutoff))
    }
}
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LfoParameters {
    pub(crate) shape: Shape,
    #[serde(default)]
    pub(crate) shared: bool,
    #[serde(default)]
    pub(crate) wide_rate: bool,
    pub(crate) rate: f32,
    pub(crate) phase: f32,
    pub(crate) depth: f32,
}

impl Default for LfoParameters {
    fn default() -> Self {
        Self::with_rate(2.0)
    }
}

impl LfoParameters {
    pub(crate) fn with_rate(rate_hz: f32) -> Self {
        Self {
            shape: Shape::Sine,
            shared: false,
            wide_rate: false,
            rate: (rate_hz / MIN_RATE_HZ).log10() / (MAX_RATE_HZ / MIN_RATE_HZ).log10(),
            phase: 0.0,
            depth: 1.0,
        }
    }

    pub(crate) fn rate_hz(self) -> f32 {
        let [min, max] = if self.wide_rate {
            WIDE_RATE_HZ
        } else {
            [MIN_RATE_HZ, MAX_RATE_HZ]
        };
        (min * (max / min).powf(self.rate)).clamp(min, max)
    }
}
#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TuningParameters {
    pub(crate) glide_ms: f32,
    pub(crate) cents: f32,
}

pub(crate) const ATTACK_DECAY_MAX_MS: f32 = 5000.0;
pub(crate) const RELEASE_MAX_MS: f32 = 10000.0;
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnvelopeParameters {
    pub(crate) attack: f32,
    pub(crate) decay: f32,
    pub(crate) sustain: f32,
    pub(crate) release: f32,
    pub(crate) curve: crate::envelope::Curve,
    pub(crate) fast: bool,
    #[serde(default)]
    pub(crate) one_shot: bool,
}

impl Default for EnvelopeParameters {
    fn default() -> Self {
        Self::from_times(10.0, 200.0, 0.75, 350.0)
    }
}

impl EnvelopeParameters {
    pub(crate) fn from_times(attack_ms: f32, decay_ms: f32, sustain: f32, release_ms: f32) -> Self {
        Self {
            attack: attack_ms.log10() / ATTACK_DECAY_MAX_MS.log10(),
            decay: decay_ms.log10() / ATTACK_DECAY_MAX_MS.log10(),
            sustain,
            release: release_ms.log10() / RELEASE_MAX_MS.log10(),
            curve: crate::envelope::Curve::Linear,
            fast: false,
            one_shot: false,
        }
    }

    pub(crate) fn settings(self) -> Result<crate::envelope::EnvelopeSettings, &'static str> {
        crate::envelope::EnvelopeSettings::new(
            self.attack_ms(),
            self.decay_ms(),
            self.sustain,
            self.release_ms(),
        )
        .map(|settings| settings.with_curve(self.curve).with_one_shot(self.one_shot))
    }

    pub(crate) fn attack_ms(self) -> f32 {
        self.time_ms(ATTACK_DECAY_MAX_MS, self.attack)
    }

    pub(crate) fn decay_ms(self) -> f32 {
        self.time_ms(ATTACK_DECAY_MAX_MS, self.decay)
    }

    pub(crate) fn release_ms(self) -> f32 {
        self.time_ms(RELEASE_MAX_MS, self.release)
    }

    fn time_ms(self, maximum: f32, position: f32) -> f32 {
        if self.fast { maximum * 0.25 } else { maximum }.powf(position)
    }
}
