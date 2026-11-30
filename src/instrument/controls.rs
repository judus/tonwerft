//! Canonical module controls available to external controllers.

use super::ModuleSettings;
use crate::{
    filter::{KeyTracking, Response},
    lfo::Shape,
    oscillator::{WaveSwitch, Waveform},
};
#[cfg(target_os = "linux")]
use crate::{
    oscillator::{MAX_GLIDE_MS, PULSE_WIDTH_RANGE, TRANSPOSE_RANGE},
    pitch_sweep::PitchSweep,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SwitchOutput {
    A,
    B,
    C,
}

impl SwitchOutput {
    pub(crate) const ALL: [Self; crate::voice_graph::SWITCH_OUTPUTS] = [Self::A, Self::B, Self::C];

    pub(crate) const fn index(self) -> usize {
        match self {
            Self::A => 0,
            Self::B => 1,
            Self::C => 2,
        }
    }

    #[cfg(target_os = "linux")]
    const fn label(self) -> &'static str {
        match self {
            Self::A => "Out A",
            Self::B => "Out B",
            Self::C => "Out C",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Parameter {
    OscillatorPitch,
    OscillatorPhase,
    OscillatorLevel,
    FineTune,
    Transpose,
    PulseWidth,
    PulseMix,
    OscillatorShape(Waveform),
    OscillatorWave(WaveSwitch),
    OscillatorSync,
    Cutoff,
    Resonance,
    FilterMix,
    FilterMode(Response),
    FilterTracking(KeyTracking),
    Attack,
    Decay,
    Sustain,
    Release,
    EnvelopeCurve(crate::envelope::Curve),
    EnvelopeFast,
    EnvelopeTrigger,
    LfoRate,
    LfoPhase,
    LfoDepth,
    LfoShape(Shape),
    LfoShared,
    LfoWideRate,
    RoutingOutput(SwitchOutput),
    Glide,
    MasterTune,
    Level,
    Pan,
    MixOne,
    MixTwo,
    MixThree,
    SweepStart,
    SweepEnd,
    SweepTime,
    PercussionMode(crate::percussion::Mode),
    PercussionSweep(crate::percussion::Direction),
    PercussionTune,
    PercussionFine,
    PercussionRange,
    PercussionTime,
}

impl Parameter {
    pub(crate) fn choices(settings: ModuleSettings) -> &'static [Self] {
        use Parameter::{
            Attack, Cutoff, Decay, FilterMix, FineTune, Glide, Level, LfoDepth, LfoPhase, LfoRate,
            MixOne, MixThree, MixTwo, OscillatorLevel, OscillatorPhase, OscillatorPitch, Pan,
            PulseMix, PulseWidth, Release, Resonance, Sustain, SweepEnd, SweepStart, SweepTime,
            Transpose,
        };
        match settings {
            ModuleSettings::Oscillator(_) => &[
                OscillatorPitch,
                OscillatorPhase,
                OscillatorLevel,
                FineTune,
                Transpose,
                PulseWidth,
                PulseMix,
                Self::OscillatorShape(Waveform::Sine),
                Self::OscillatorShape(Waveform::Saw),
                Self::OscillatorShape(Waveform::Pulse),
                Self::OscillatorShape(Waveform::SawPulse),
                Self::OscillatorShape(Waveform::COMBINED_SAW),
                Self::OscillatorWave(WaveSwitch::Saw),
                Self::OscillatorWave(WaveSwitch::Triangle),
                Self::OscillatorWave(WaveSwitch::Pulse),
                Self::OscillatorSync,
            ],
            ModuleSettings::Filter(_) => &[
                Cutoff,
                Resonance,
                FilterMix,
                Self::FilterMode(Response::LowHigh),
                Self::FilterMode(Response::BandPass),
                Self::FilterMode(Response::LowPass24),
                Self::FilterMode(Response::ResonantLowPass24),
                Self::FilterTracking(KeyTracking::Off),
                Self::FilterTracking(KeyTracking::Half),
                Self::FilterTracking(KeyTracking::Full),
            ],
            ModuleSettings::Envelope(_) => &[
                Attack,
                Decay,
                Sustain,
                Release,
                Self::EnvelopeCurve(crate::envelope::Curve::Linear),
                Self::EnvelopeCurve(crate::envelope::Curve::Exponential),
                Self::EnvelopeFast,
                Self::EnvelopeTrigger,
            ],
            ModuleSettings::Lfo(_) => &[
                LfoRate,
                LfoPhase,
                LfoDepth,
                Self::LfoShape(Shape::Sine),
                Self::LfoShape(Shape::Triangle),
                Self::LfoShape(Shape::Saw),
                Self::LfoShape(Shape::Square),
                Self::LfoShape(Shape::SampleHold),
                Self::LfoShape(Shape::Noise),
                Self::LfoShared,
                Self::LfoWideRate,
            ],
            ModuleSettings::RoutingSwitch(_) => &[
                Self::RoutingOutput(SwitchOutput::A),
                Self::RoutingOutput(SwitchOutput::B),
                Self::RoutingOutput(SwitchOutput::C),
            ],
            ModuleSettings::NoteToPitch(_) => &[Glide, Self::MasterTune],
            ModuleSettings::LevelPan { .. } => &[Level, Pan],
            ModuleSettings::MonoMixer(_) => &[MixOne, MixTwo, MixThree],
            ModuleSettings::PitchSweep(_) => &[SweepStart, SweepEnd, SweepTime],
            ModuleSettings::Percussion(_) => &[
                Self::PercussionTune,
                Self::PercussionFine,
                Self::PercussionRange,
                Self::PercussionTime,
                Self::PercussionMode(crate::percussion::Mode::Single),
                Self::PercussionMode(crate::percussion::Mode::Fm),
                Self::PercussionMode(crate::percussion::Mode::Pair),
                Self::PercussionMode(crate::percussion::Mode::Dynamic),
                Self::PercussionMode(crate::percussion::Mode::FmNoise),
                Self::PercussionMode(crate::percussion::Mode::Noise),
                Self::PercussionSweep(crate::percussion::Direction::Up),
                Self::PercussionSweep(crate::percussion::Direction::Off),
                Self::PercussionSweep(crate::percussion::Direction::Down),
            ],
            _ => &[],
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::OscillatorPitch => "Pitch",
            Self::OscillatorPhase => "Start phase",
            Self::OscillatorLevel | Self::Level => "Level",
            Self::FineTune | Self::PercussionFine => "Fine tune",
            Self::Transpose => "Transpose",
            Self::PulseWidth => "Pulse width",
            Self::PulseMix => "Pulse mix",
            Self::OscillatorShape(Waveform::Sine) | Self::LfoShape(Shape::Sine) => "Sine",
            Self::OscillatorShape(Waveform::Saw) | Self::LfoShape(Shape::Saw) => "Saw",
            Self::OscillatorShape(Waveform::Pulse) => "Pulse",
            Self::OscillatorShape(Waveform::SawPulse) => "Mix",
            Self::OscillatorShape(Waveform::Combined { .. }) => "Wave switches",
            Self::OscillatorWave(wave) => wave.label(),
            Self::LfoShape(Shape::Triangle) => "Triangle",
            Self::LfoShape(Shape::Square) => "Square",
            Self::LfoShape(Shape::SampleHold) => "Sample and hold",
            Self::LfoShape(Shape::Noise) => "Noise",
            Self::LfoShared => "Shared LFO",
            Self::LfoWideRate => "Wide LFO rate",
            Self::OscillatorSync => "Sync",
            Self::FilterMode(Response::LowHigh) => "LP / HP mode",
            Self::FilterMode(Response::BandPass) => "Band pass",
            Self::FilterMode(Response::LowPass24) => "24 dB low-pass",
            Self::FilterMode(Response::ResonantLowPass24) => "Self-oscillating 24 dB low-pass",
            Self::FilterTracking(tracking) => tracking.label(),
            Self::Cutoff => "Cutoff",
            Self::Resonance => "Resonance",
            Self::FilterMix => "LP / HP mix",
            Self::Attack => "Attack",
            Self::Decay => "Decay",
            Self::Sustain => "Sustain",
            Self::Release => "Release",
            Self::EnvelopeCurve(crate::envelope::Curve::Linear) => "Linear decay / release",
            Self::EnvelopeCurve(crate::envelope::Curve::Exponential) => {
                "Exponential decay / release"
            }
            Self::EnvelopeFast => "Fast envelope",
            Self::EnvelopeTrigger => "One-shot envelope",
            Self::LfoRate => "Rate",
            Self::LfoPhase => "Phase",
            Self::LfoDepth => "Depth",
            Self::RoutingOutput(output) => output.label(),
            Self::Glide => "Glide",
            Self::MasterTune => "Master tune",
            Self::Pan => "Pan",
            Self::MixOne => "Input 1",
            Self::MixTwo => "Input 2",
            Self::MixThree => "Input 3",
            Self::SweepStart => "Start",
            Self::SweepEnd => "End",
            Self::SweepTime => "Time",
            Self::PercussionTune => "Tune",
            Self::PercussionRange => "Sweep range",
            Self::PercussionTime => "Sweep speed",
            Self::PercussionMode(mode) => mode.label(),
            Self::PercussionSweep(direction) => direction.label(),
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn set(self, settings: &mut ModuleSettings, position: f32, presses: u32) {
        use ModuleSettings::{Envelope, Filter, LevelPan, Lfo, MonoMixer, NoteToPitch, Oscillator};
        debug_assert!((0.0..=1.0).contains(&position));
        let parameter = match (settings, self) {
            (Oscillator(value), Self::OscillatorPitch) => &mut value.pitch,
            (Oscillator(value), Self::OscillatorPhase) => &mut value.phase,
            (Oscillator(value), Self::OscillatorLevel) => &mut value.level,
            (Oscillator(value), Self::FineTune) => {
                value.detune = position.mul_add(100.0, -50.0);
                return;
            }
            (Oscillator(value), Self::Transpose) => {
                let lo = *TRANSPOSE_RANGE.start();
                let span = f32::from(lo.abs_diff(*TRANSPOSE_RANGE.end()));
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "Round the bounded knob position to the nearest semitone."
                )]
                let offset = (position * span).round() as i16;
                value.transpose = lo + offset;
                return;
            }
            (Oscillator(value), Self::PulseWidth) => {
                let [lo, hi] = [*PULSE_WIDTH_RANGE.start(), *PULSE_WIDTH_RANGE.end()];
                value.pulse_width = position.mul_add(hi - lo, lo).clamp(lo, hi);
                return;
            }
            (Oscillator(value), Self::PulseMix) => &mut value.pulse_mix,
            (Filter(value), Self::Cutoff) => &mut value.cutoff,
            (Filter(value), Self::Resonance) => &mut value.resonance,
            (Filter(value), Self::FilterMix) => &mut value.low_high,
            (ModuleSettings::Percussion(value), Self::PercussionTune) => &mut value.tune,
            (ModuleSettings::Percussion(value), Self::PercussionFine) => &mut value.fine,
            (ModuleSettings::Percussion(value), Self::PercussionRange) => &mut value.sweep_range,
            (ModuleSettings::Percussion(value), Self::PercussionTime) => &mut value.sweep_time,
            (Envelope(value), Self::Attack) => &mut value.attack,
            (Envelope(value), Self::Decay) => &mut value.decay,
            (Envelope(value), Self::Sustain) => &mut value.sustain,
            (Envelope(value), Self::Release) => &mut value.release,
            (Lfo(value), Self::LfoRate) => &mut value.rate,
            (Lfo(value), Self::LfoPhase) => &mut value.phase,
            (Lfo(value), Self::LfoDepth) => &mut value.depth,
            (NoteToPitch(tuning), Self::Glide) => {
                tuning.glide_ms = position.powi(2) * MAX_GLIDE_MS;
                return;
            }
            (NoteToPitch(tuning), Self::MasterTune) => {
                tuning.cents = position.mul_add(200.0, -100.0);
                return;
            }
            (LevelPan { level, .. }, Self::Level) => level,
            (LevelPan { pan, .. }, Self::Pan) => pan,
            (MonoMixer(gains), Self::MixOne) => &mut gains[0],
            (MonoMixer(gains), Self::MixTwo) => &mut gains[1],
            (MonoMixer(gains), Self::MixThree) => &mut gains[2],
            (ModuleSettings::PitchSweep(sweep), Self::SweepStart) => {
                sweep.start_hz = sweep_value(PitchSweep::FREQUENCY, position);
                return;
            }
            (ModuleSettings::PitchSweep(sweep), Self::SweepEnd) => {
                sweep.end_hz = sweep_value(PitchSweep::FREQUENCY, position);
                return;
            }
            (ModuleSettings::PitchSweep(sweep), Self::SweepTime) => {
                sweep.time_ms = sweep_value(PitchSweep::TIME, position);
                return;
            }
            (settings, parameter) => {
                parameter.press(settings, presses);
                return;
            }
        };
        *parameter = position;
    }

    #[cfg(target_os = "linux")]
    fn press(self, settings: &mut ModuleSettings, presses: u32) {
        use ModuleSettings::{Envelope, Filter, Lfo, Oscillator};
        match (settings, self) {
            (Oscillator(value), Self::OscillatorShape(shape)) => {
                if presses > 0 {
                    value.shape = shape;
                }
            }
            (Oscillator(value), Self::OscillatorWave(wave)) => {
                if !presses.is_multiple_of(2) {
                    wave.toggle(&mut value.shape);
                }
            }
            (Oscillator(value), Self::OscillatorSync) => {
                value.sync_enabled ^= !presses.is_multiple_of(2);
            }
            (Filter(value), Self::FilterTracking(tracking)) => {
                if presses > 0 {
                    value.tracking = tracking;
                }
            }
            (Filter(value), Self::FilterMode(mode)) => {
                if presses > 0 {
                    value.response = mode;
                }
            }
            (Envelope(value), Self::EnvelopeCurve(curve)) => {
                if presses > 0 {
                    value.curve = curve;
                }
            }
            (ModuleSettings::Percussion(value), Self::PercussionMode(mode)) => {
                if presses > 0 {
                    value.mode = mode;
                }
            }
            (ModuleSettings::Percussion(value), Self::PercussionSweep(direction)) => {
                if presses > 0 {
                    value.direction = direction;
                }
            }
            (Envelope(value), Self::EnvelopeTrigger) => {
                value.one_shot ^= !presses.is_multiple_of(2);
            }
            (Envelope(value), Self::EnvelopeFast) => {
                value.fast ^= !presses.is_multiple_of(2);
            }
            (Lfo(value), Self::LfoWideRate) => {
                value.wide_rate ^= !presses.is_multiple_of(2);
            }
            (Lfo(value), Self::LfoShared) => {
                value.shared ^= !presses.is_multiple_of(2);
            }
            (Lfo(value), Self::LfoShape(shape)) => {
                if presses > 0 {
                    value.shape = shape;
                }
            }
            (ModuleSettings::RoutingSwitch(enabled), Self::RoutingOutput(output)) => {
                enabled[output.index()] ^= !presses.is_multiple_of(2);
            }
            _ => unreachable!("The control target was checked against the module's parameters"),
        }
    }
}

#[cfg(target_os = "linux")]
fn sweep_value(range: std::ops::RangeInclusive<f32>, position: f32) -> f32 {
    let lo = *range.start();
    let hi = *range.end();
    (lo * (hi / lo).powf(position)).clamp(lo, hi)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{ModuleSettings, Parameter, Waveform};

    #[test]
    fn switch_bindings_select_one_choice_or_toggle_on_a_press() {
        let mut settings =
            ModuleSettings::Oscillator(crate::instrument::OscillatorParameters::default());
        let saw = Parameter::OscillatorShape(Waveform::Saw);
        let sync = Parameter::OscillatorSync;
        saw.set(&mut settings, 0.0, 0);
        assert!(
            matches!(settings, ModuleSettings::Oscillator(value) if value.shape == Waveform::Sine)
        );

        // The MIDI press and release can land in one UI frame.
        saw.set(&mut settings, 0.0, 1);
        assert!(
            matches!(settings, ModuleSettings::Oscillator(value) if value.shape == Waveform::Saw)
        );
        sync.set(&mut settings, 0.0, 1);
        sync.set(&mut settings, 1.0, 0);
        assert!(matches!(settings, ModuleSettings::Oscillator(value) if !value.sync_enabled));
        sync.set(&mut settings, 0.0, 2);
        assert!(matches!(settings, ModuleSettings::Oscillator(value) if !value.sync_enabled));
    }
}
