//! Host-independent monophonic voice and validated control values.

use crate::{
    envelope::{AmplitudeEnvelope, EnvelopeSettings},
    filter::{Response, Settings as FilterSettings},
    performance::{Velocity, Wheels},
    voice_graph::{GraphPlayer, OscillatorControl, Plan, Stage},
};

/// A standard MIDI note, validated at the application boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Note(u8);

impl Note {
    pub(crate) const C2: Self = Self(36);
    pub(crate) fn new(number: u8) -> Result<Self, &'static str> {
        if number > 127 {
            return Err("MIDI note must be between 0 and 127");
        }
        Ok(Self(number))
    }

    pub(crate) const fn number(self) -> u8 {
        self.0
    }

    pub(crate) fn frequency(self) -> f64 {
        440.0 * 2.0_f64.powf((f64::from(self.0) - 69.0) / 12.0)
    }
}

/// A bounded, finite output level in decibels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Level(f32);

impl Default for Level {
    fn default() -> Self {
        Self(-12.0)
    }
}

impl Level {
    pub(crate) const fn db(self) -> f32 {
        self.0
    }

    pub(crate) fn new(db: f32) -> Result<Self, &'static str> {
        if !db.is_finite() || !(-60.0..=0.0).contains(&db) {
            return Err("Output level must be finite and between -60 and 0 dB");
        }
        Ok(Self(db))
    }

    pub(crate) fn amplitude(self) -> f64 {
        10.0_f64.powf(f64::from(self.0) / 20.0)
    }
}

/// A prepared level and pan with unity gain at the center.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VoiceOutput([f64; 2]);

impl Default for VoiceOutput {
    fn default() -> Self {
        Self([1.0; 2])
    }
}

impl VoiceOutput {
    pub(crate) fn new(db: f32, pan: f32) -> Result<Self, &'static str> {
        if !(-1.0..=1.0).contains(&pan) {
            return Err("Pan must be finite and between -1 and 1");
        }
        let level = Level::new(db)?.amplitude();
        let pan = f64::from(pan);
        Ok(Self([
            level * (1.0 - pan.max(0.0)),
            level * (1.0 + pan.min(0.0)),
        ]))
    }
}

/// Validated, ordered control command; timing is quantized to audio blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Control {
    pub(crate) note: Option<Note>,
    pub(crate) velocity: Velocity,
    pub(crate) envelope: EnvelopeSettings,
    pub(crate) output: VoiceOutput,
    pub(crate) graph: Plan<OscillatorControl, FilterSettings>,
    pub(crate) wheels: Wheels,
}

impl Default for Control {
    fn default() -> Self {
        Self {
            note: None,
            velocity: Velocity::default(),
            envelope: EnvelopeSettings::default(),
            output: VoiceOutput::default(),
            graph: Plan::oscillator(OscillatorControl::default()),
            wheels: Wheels::default(),
        }
    }
}

impl Control {
    pub(crate) fn validate_note(&self, note: Note, rate: SampleRate) -> Result<(), &'static str> {
        if self.graph.nodes().any(|node| {
            matches!(node.stage, Stage::Oscillator { settings: osc, .. } if !rate.supports(osc.with_wheels(self.wheels, rate).frequency(note)))
        }) {
            return Err("Tuned note exceeds the output sample rate's Nyquist limit");
        }
        Ok(())
    }
}

/// Host-provided sample rate, validated once when the audio host opens.
#[derive(Clone, Copy)]
pub(crate) struct SampleRate(u32);

impl SampleRate {
    pub(crate) fn new(hz: u32) -> Result<Self, &'static str> {
        if !(32_000..=384_000).contains(&hz) {
            return Err("Audio sample rate must be between 32000 and 384000 Hz");
        }
        Ok(Self(hz))
    }

    pub(crate) const fn hz(self) -> u32 {
        self.0
    }

    pub(crate) fn modulated_hz(self, value: f64, minimum: f64) -> Result<f64, &'static str> {
        if !value.is_finite() || value <= 0.0 {
            return Err("Frequency must be finite and positive");
        }
        // Reserve headroom below Nyquist for extreme modulation.
        Ok(value.clamp(minimum, 0.45 * f64::from(self.0)))
    }

    pub(crate) fn prepare_filter(
        self,
        hz: f64,
        resonance: f32,
        response: Response,
        low_high: f32,
    ) -> Result<FilterSettings, &'static str> {
        FilterSettings::prepare(hz, f64::from(self.0), resonance, response, low_high)
    }

    pub(crate) fn supports(self, frequency: f64) -> bool {
        frequency.is_finite() && frequency > 0.0 && frequency < f64::from(self.0) * 0.5
    }
}

/// One voice. The rendering thread exclusively owns its mutable state.
pub(crate) struct SoundGenerator {
    rate: SampleRate,
    audio: GraphPlayer,
    envelope: AmplitudeEnvelope,
    held: Option<Note>,
    channel_gain: [f64; 2],
    target_output: VoiceOutput,
    velocity_gain: f64,
    gain_step: f64,
}

impl SoundGenerator {
    pub(crate) fn new(rate: SampleRate) -> Self {
        Self {
            rate,
            audio: GraphPlayer::new(rate),
            envelope: AmplitudeEnvelope::new(rate.hz()),
            held: None,
            channel_gain: [1.0; 2],
            target_output: VoiceOutput::default(),
            velocity_gain: 1.0,
            gain_step: 1.0 / (0.005 * f64::from(rate.hz())),
        }
    }

    pub(crate) fn apply(&mut self, control: &Control) {
        self.apply_tuned(control, 1.0);
    }

    pub(crate) fn apply_tuned(&mut self, control: &Control, ratio: f64) {
        let graph = control.graph.map_settings(
            |settings| {
                settings
                    .with_wheels(control.wheels, self.rate)
                    .with_voice_tuning(ratio)
            },
            |settings| settings.with_wheels(control.wheels),
        );
        if self.audio.set_topology(&graph) {
            self.envelope = AmplitudeEnvelope::new(self.rate.hz());
            self.held = None;
        }
        self.audio.apply(
            &graph,
            control.note,
            self.held,
            self.envelope.is_idle(),
            control.wheels,
        );
        self.envelope.configure(control.envelope);
        if control.note.is_some() {
            self.velocity_gain = control.velocity.gain();
        }
        self.target_output = VoiceOutput(control.output.0.map(|gain| gain * self.velocity_gain));
        if self.envelope.is_idle() {
            self.channel_gain = self.target_output.0;
        }
        match (self.held, control.note) {
            (None, Some(_)) => self.set_gate(true),
            (Some(_), None) => self.set_gate(false),
            _ => {}
        }
        self.held = control.note;
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.envelope.is_idle()
    }

    pub(crate) fn reset(&mut self) {
        *self = Self::new(self.rate);
    }

    pub(crate) fn release(&mut self) {
        if self.held.take().is_some() {
            self.set_gate(false);
        }
    }

    fn set_gate(&mut self, open: bool) {
        let from_silence = self.envelope.is_idle();
        self.envelope.set_gate(open);
        self.audio.set_gate(open, self.velocity_gain, from_silence);
    }

    pub(crate) fn next_frame(&mut self) -> [f64; 2] {
        self.next_frame_with_lfos(None)
    }

    pub(crate) fn next_frame_with_lfos(
        &mut self,
        lfos: Option<&dyn crate::voice_graph::LfoFrame>,
    ) -> [f64; 2] {
        let sample = self.render_mono(lfos);
        for (gain, target) in self.channel_gain.iter_mut().zip(self.target_output.0) {
            *gain += (target - *gain).clamp(-self.gain_step, self.gain_step);
        }
        self.channel_gain.map(|gain| sample * gain)
    }

    fn render_mono(&mut self, lfos: Option<&dyn crate::voice_graph::LfoFrame>) -> f64 {
        self.audio.next_sample(lfos) * self.envelope.next_sample()
    }

    #[cfg(test)]
    pub(crate) fn next_sample(&mut self) -> f64 {
        self.render_mono(None)
    }
}

#[cfg(test)]
mod tests {
    use super::{Control, Level, Note, SampleRate, SoundGenerator};
    use crate::voice_graph::{OscillatorControl, Plan};

    fn with_level(
        db: f32,
    ) -> Result<Plan<OscillatorControl, crate::filter::Settings>, &'static str> {
        Ok(Plan::oscillator(OscillatorControl {
            level: Level::new(db)?,
            ..OscillatorControl::default()
        }))
    }

    #[test]
    fn start_phase_changes_the_next_fresh_attack_without_disturbing_the_held_note()
    -> Result<(), &'static str> {
        let rate = SampleRate::new(48_000)?;
        let mut baseline = SoundGenerator::new(rate);
        let mut edited = SoundGenerator::new(rate);
        let original = Control {
            note: Some(Note::new(69)?),
            ..Control::default()
        };
        let new_phase = Control {
            graph: Plan::oscillator(OscillatorControl {
                phase: 0.25,
                ..OscillatorControl::default()
            }),
            ..original
        };

        baseline.apply(&original);
        edited.apply(&original);
        for _ in 0..480 {
            assert_eq!(
                baseline.next_sample().to_bits(),
                edited.next_sample().to_bits()
            );
        }
        edited.apply(&new_phase);
        for _ in 0..480 {
            assert_eq!(
                baseline.next_sample().to_bits(),
                edited.next_sample().to_bits()
            );
        }

        baseline.apply(&Control {
            note: None,
            ..original
        });
        edited.apply(&Control {
            note: None,
            ..new_phase
        });
        for _ in 0..24_000 {
            assert_eq!(
                baseline.next_sample().to_bits(),
                edited.next_sample().to_bits()
            );
        }
        baseline.apply(&original);
        edited.apply(&new_phase);
        let difference = (0..48)
            .map(|_| (edited.next_sample() - baseline.next_sample()).abs())
            .fold(0.0, f64::max);
        assert!(difference > 0.0003);
        Ok(())
    }

    #[test]
    fn held_notes_retune_from_settings_and_every_shape_releases() -> Result<(), &'static str> {
        for waveform in crate::oscillator::Waveform::BASIC {
            let mut voice = SoundGenerator::new(SampleRate::new(48_000)?);
            let mut control = Control {
                note: Some(Note::new(69)?),
                ..Control::default()
            };
            voice.apply(&control);
            for _ in 0..480 {
                voice.next_sample();
            }
            control.graph = Plan::oscillator(OscillatorControl {
                settings: crate::oscillator::OscillatorSettings::new(waveform, 12, 50.0, 0.5)?,
                ..OscillatorControl::default()
            });
            voice.apply(&control);
            for _ in 0..480 {
                voice.next_sample();
            }
            let mut previous = voice.next_sample();
            let mut crossings = 0;
            for _ in 0..48_000 {
                let sample = voice.next_sample();
                assert!(sample.is_finite() && sample.abs() <= 0.252);
                if previous <= 0.0 && sample > 0.0 {
                    crossings += 1;
                }
                previous = sample;
            }
            assert!(
                (905..=907).contains(&crossings),
                "held-note retuning for {waveform:?}"
            );
            control.note = None;
            voice.apply(&control);
            for _ in 0..24_000 {
                voice.next_sample();
            }
            assert!((0..100).all(|_| voice.next_sample().abs() < f64::EPSILON));
        }
        Ok(())
    }

    #[test]
    fn invalid_controls_and_sample_rates_are_rejected() {
        assert!(Note::new(128).is_err());
        for db in [f32::NAN, f32::INFINITY, -61.0, 1.0] {
            assert!(Level::new(db).is_err());
        }
        for rate in [0, 8_000, 384_001] {
            assert!(SampleRate::new(rate).is_err());
        }
    }

    #[test]
    fn a4_pitch_release_and_output_bounds_hold_across_sample_rates() -> Result<(), &'static str> {
        for rate in [44_100, 48_000, 96_000] {
            let mut voice = SoundGenerator::new(SampleRate::new(rate)?);
            assert!((0..100).all(|_| voice.next_sample().abs() < f64::EPSILON));
            voice.apply(&Control {
                note: Some(Note::new(69)?),
                graph: with_level(-12.0)?,
                ..Control::default()
            });
            // Allow attack to finish before measuring exactly one second of crossings.
            for _ in 0..rate / 100 {
                voice.next_sample();
            }
            let mut crossings = 0;
            let mut previous = voice.next_sample();
            let mut peak = 0.0_f64;
            let mut max_step = 0.0_f64;
            for _ in 0..rate {
                let sample = voice.next_sample();
                if previous <= 0.0 && sample > 0.0 {
                    crossings += 1;
                }
                max_step = max_step.max((sample - previous).abs());
                peak = peak.max(sample.abs());
                previous = sample;
            }
            assert!(
                (439..=441).contains(&crossings),
                "wrong A4 pitch at {rate} Hz"
            );
            assert!((0.250..=0.252).contains(&peak));
            assert!(max_step < 0.02);
            voice.apply(&Control {
                note: None,
                graph: with_level(-12.0)?,
                ..Control::default()
            });
            for _ in 0..rate / 2 {
                let sample = voice.next_sample();
                assert!((sample - previous).abs() < 0.02);
                previous = sample;
            }
            assert!((0..100).all(|_| voice.next_sample().abs() < f64::EPSILON));
        }
        Ok(())
    }

    #[test]
    fn octave_and_gain_changes_are_audible_without_amplitude_jumps() -> Result<(), &'static str> {
        let mut voice = SoundGenerator::new(SampleRate::new(48_000)?);
        voice.apply(&Control {
            note: Some(Note::new(81)?),
            graph: with_level(-6.0)?,
            ..Control::default()
        });
        let mut crossings = 0;
        let mut previous = 0.0;
        for _ in 0..48_000 {
            let sample = voice.next_sample();
            if previous <= 0.0 && sample > 0.0 {
                crossings += 1;
            }
            previous = sample;
        }
        assert!((879..=881).contains(&crossings));
        voice.apply(&Control {
            note: Some(Note::new(81)?),
            graph: with_level(-60.0)?,
            ..Control::default()
        });
        let mut peak = 0.0_f64;
        for frame in 0..1_000 {
            let sample = voice.next_sample();
            assert!((sample - previous).abs() < 0.07);
            if frame > 500 {
                peak = peak.max(sample.abs());
            }
            previous = sample;
        }
        assert!(peak < 0.0011);
        Ok(())
    }
}
