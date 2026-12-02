//! Coordinates validated voice commands without depending on GUI or audio APIs.

pub(crate) mod audition;
#[cfg(feature = "desktop")]
pub(crate) mod midi;

use crate::{
    envelope::EnvelopeSettings,
    generator::{Control, Level, Note, SampleRate, VoiceOutput},
    lfo,
    oscillator::{OscillatorSettings, PulseWidth, Waveform},
    performance::Wheels,
    pitch_sweep::PitchSweep,
    playback::{
        Command, KeyboardLayout, LIVE_KEYS, LayerSet, LiveControl, Playback, Sequence, Step,
        Voicing,
    },
    sequencer::{Pattern, STEPS},
    voice_graph::{OscillatorControl, Pitch, Plan},
};

#[derive(Clone, Copy)]
pub(crate) struct LfoRequest {
    pub(crate) shape: lfo::Shape,
    pub(crate) rate_hz: f32,
    pub(crate) phase_turns: f32,
    pub(crate) depth: f32,
    pub(crate) shared: bool,
}

impl LfoRequest {
    fn prepare(self) -> Result<lfo::Settings, &'static str> {
        lfo::Settings::prepare(
            self.shape,
            self.rate_hz,
            self.phase_turns,
            self.depth,
            self.shared,
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) struct FilterRequest {
    pub(crate) cutoff_hz: f64,
    pub(crate) resonance: f32,
    pub(crate) response: crate::filter::Response,
    pub(crate) low_high: f32,
    pub(crate) wheel_depths: Wheels,
}

#[derive(Clone, Copy)]
pub(crate) enum PitchRequest {
    Note { ratio: f64, glide_ms: f32 },
    Fixed(f64),
    Sweep(PitchSweep),
}

#[derive(Clone, Copy)]
pub(crate) struct OscillatorRequest {
    pub(crate) level_db: f32,
    pub(crate) waveform: Waveform,
    pub(crate) semitones: i16,
    pub(crate) detune: f32,
    pub(crate) pitch: PitchRequest,
    pub(crate) start_phase_turns: f64,
    pub(crate) pulse_width: f32,
    pub(crate) sync_enabled: bool,
    pub(crate) pulse_mix: f32,
    pub(crate) wheel_depths: Wheels,
}

impl Default for OscillatorRequest {
    fn default() -> Self {
        let oscillator = OscillatorSettings::default();
        Self {
            level_db: Level::default().db(),
            waveform: oscillator.waveform,
            semitones: oscillator.semitones(),
            detune: oscillator.detune(),
            pitch: PitchRequest::Note {
                ratio: 1.0,
                glide_ms: 0.0,
            },
            start_phase_turns: 0.0,
            pulse_width: 0.5,
            sync_enabled: true,
            pulse_mix: oscillator.pulse_mix,
            wheel_depths: Wheels::default(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct OutputRequest {
    pub(crate) level_db: f32,
    pub(crate) pan: f32,
}

/// Unvalidated application input, shared by current and future host adapters.
#[derive(Clone, Copy)]
pub(crate) struct VoiceRequest {
    pub(crate) note: Option<u8>,
    pub(crate) attack_ms: f32,
    pub(crate) decay_ms: f32,
    pub(crate) sustain: f32,
    pub(crate) release_ms: f32,
    pub(crate) envelope_curve: crate::envelope::Curve,
    pub(crate) envelope_one_shot: bool,
    pub(crate) output: OutputRequest,
    pub(crate) wheels: Wheels,
    pub(crate) graph: Plan<OscillatorRequest, FilterRequest>,
}

impl Default for VoiceRequest {
    fn default() -> Self {
        let envelope = EnvelopeSettings::default();
        Self {
            note: None,
            attack_ms: envelope.attack_ms(),
            decay_ms: envelope.decay_ms(),
            sustain: envelope.sustain(),
            release_ms: envelope.release_ms(),
            envelope_curve: envelope.curve,
            envelope_one_shot: envelope.one_shot,
            output: OutputRequest::default(),
            wheels: Wheels::default(),
            graph: Plan::oscillator(OscillatorRequest::default()),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SequenceRequest {
    pub(crate) playing: bool,
    pub(crate) pattern: Pattern,
    pub(crate) bass: Option<VoiceRequest>,
    pub(crate) kick: Option<VoiceRequest>,
}

#[allow(
    clippy::large_enum_variant,
    reason = "Editor frames carry both bounded graph requests inline to avoid allocating per frame."
)]
pub(crate) enum PlaybackRequest {
    Live(LayerSet<VoiceRequest>, Voicing<u8>, KeyboardLayout),
    Sequence(SequenceRequest),
}

/// Output port for bounded, ordered control commands. Failure must not mutate state.
pub(crate) trait ControlSink {
    fn publish(&mut self, control: &Command) -> Result<(), &'static str>;
}

/// An off-thread sink for retrieving the latest fully validated command.
#[cfg(feature = "desktop")]
#[derive(Default)]
pub(crate) struct PendingControl(Option<Command>);

#[cfg(feature = "desktop")]
impl ControlSink for PendingControl {
    fn publish(&mut self, command: &Command) -> Result<(), &'static str> {
        self.0 = Some(*command);
        Ok(())
    }
}

#[cfg(feature = "desktop")]
impl PendingControl {
    pub(crate) fn take(&mut self) -> Option<Command> {
        self.0.take()
    }
}

/// Owns the desired voice state and validates incoming application commands.
pub(crate) struct Controller<S: ControlSink> {
    sink: S,
    control: Command,
    sample_rate: SampleRate,
}

impl<S: ControlSink> Controller<S> {
    pub(crate) fn new(mut sink: S, sample_rate: SampleRate) -> Result<Self, &'static str> {
        let control = Command::Live(LiveControl::default());
        sink.publish(&control)?;
        Ok(Self {
            sink,
            control,
            sample_rate,
        })
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    pub(crate) fn submit(&mut self, request: &PlaybackRequest) -> Result<(), &'static str> {
        match request {
            PlaybackRequest::Live(layers, voicing, keyboard) => {
                self.update(layers, *voicing, *keyboard)
            }
            PlaybackRequest::Sequence(sequence) => self.update_sequence(sequence),
        }
    }

    /// Validate the complete update before changing or publishing any state.
    pub(crate) fn update(
        &mut self,
        requests: &LayerSet<VoiceRequest>,
        voicing: Voicing<u8>,
        keyboard: KeyboardLayout,
    ) -> Result<(), &'static str> {
        keyboard.validate()?;
        let mut layers = [None; crate::playback::STEREO_INPUTS];
        for (layer, request) in layers.iter_mut().zip(requests) {
            *layer = request
                .as_ref()
                .map(|request| self.prepare_voice(request))
                .transpose()?;
        }
        let voicing = match voicing {
            Voicing::Mono => {
                let mut enabled = layers.iter().flatten();
                if let Some(primary) = enabled.next()
                    && enabled.any(|layer| layer.note != primary.note)
                {
                    return Err("Keyboard layers must share the same note.");
                }
                Voicing::Mono
            }
            Voicing::Poly(count, notes) => {
                let mut validated = [None; LIVE_KEYS];
                for (index, note) in notes.into_iter().enumerate() {
                    if let Some(note) = note {
                        let note = Note::new(note)?;
                        for (port, layer) in layers.iter().enumerate() {
                            if let Some(layer) = layer
                                && keyboard.plays(port, note)
                            {
                                layer.validate_note(note, self.sample_rate)?;
                            }
                        }
                        if validated[..index].contains(&Some(note)) {
                            return Err("Duplicate held note");
                        }
                        validated[index] = Some(note);
                    }
                }
                for layer in layers.iter_mut().flatten() {
                    layer.note = None;
                }
                Voicing::Poly(count, validated)
            }
        };
        self.publish(&Command::Live(LiveControl {
            layers,
            keyboard,
            voicing,
        }))
    }

    pub(crate) fn update_sequence(
        &mut self,
        request: &SequenceRequest,
    ) -> Result<(), &'static str> {
        request.pattern.validate()?;
        let bass = request
            .bass
            .as_ref()
            .map(|voice| self.prepare_voice(voice))
            .transpose()?;
        let kick = request
            .kick
            .as_ref()
            .map(|voice| self.prepare_voice(voice))
            .transpose()?;
        let mut steps = [Step {
            bass: None,
            kick: false,
        }; STEPS];
        for (index, step) in steps.iter_mut().enumerate() {
            let bass_step = request.pattern.bass[index];
            if bass_step.enabled {
                let note = Note::new(bass_step.note)?;
                if let Some(control) = &bass {
                    control.validate_note(note, self.sample_rate)?;
                }
                step.bass = Some(note);
            }
            step.kick = request.pattern.kick[index];
        }
        self.publish(&Command::Sequence(Sequence {
            playing: request.playing,
            bpm: request.pattern.bpm,
            bass,
            kick,
            steps,
        }))
    }

    fn prepare_voice(&self, request: &VoiceRequest) -> Result<Control, &'static str> {
        let graph = request.graph.try_map(
            |oscillator| self.prepare_oscillator(oscillator),
            |filter| {
                self.sample_rate
                    .prepare_filter(
                        filter.cutoff_hz,
                        filter.resonance,
                        filter.response,
                        filter.low_high,
                    )
                    .map(|settings| settings.with_wheel_depths(filter.wheel_depths))
            },
        )?;
        let control = Control {
            graph,
            wheels: request.wheels,
            note: request.note.map(Note::new).transpose()?,
            velocity: crate::performance::Velocity::default(),
            output: VoiceOutput::new(request.output.level_db, request.output.pan)?,
            envelope: EnvelopeSettings::new(
                request.attack_ms,
                request.decay_ms,
                request.sustain,
                request.release_ms,
            )?
            .with_curve(request.envelope_curve)
            .with_one_shot(request.envelope_one_shot),
        };
        if let Some(note) = control.note {
            control.validate_note(note, self.sample_rate)?;
        }
        Ok(control)
    }

    fn prepare_oscillator(
        &self,
        request: OscillatorRequest,
    ) -> Result<OscillatorControl, &'static str> {
        if !(0.0..=1.0).contains(&request.start_phase_turns) {
            return Err("Oscillator start phase must be finite and between 0 and 1 turn");
        }
        let settings = OscillatorSettings::new(
            request.waveform,
            request.semitones,
            request.detune,
            request.pulse_mix,
        )?;
        let pitch = match request.pitch {
            PitchRequest::Note { ratio, glide_ms } => {
                if !ratio.is_finite() || ratio <= 0.0 {
                    return Err("Note pitch multiplier must be finite and positive");
                }
                if !(0.0..=crate::oscillator::MAX_GLIDE_MS).contains(&glide_ms) {
                    return Err("Glide must be finite and between 0 and 2000 ms");
                }
                Pitch::Note { ratio, glide_ms }
            }
            PitchRequest::Fixed(hz) => {
                self.sample_rate.modulated_hz(hz, 1.0)?;
                Pitch::Fixed(hz)
            }
            PitchRequest::Sweep(sweep) => {
                Pitch::Sweep(sweep.prepare(self.sample_rate.hz(), settings.frequency(1.0))?)
            }
        };
        Ok(OscillatorControl {
            pitch,
            wheel_depths: request.wheel_depths,
            phase: request.start_phase_turns,
            pulse_width: PulseWidth::new(request.pulse_width)?,
            sync_enabled: request.sync_enabled,
            level: Level::new(request.level_db)?,
            settings,
        })
    }

    pub(crate) fn set_filter_cutoff(&mut self, module: usize, hz: f64) -> Result<(), &'static str> {
        let hz = self.sample_rate.modulated_hz(hz, 20.0)?;
        let Command::Live(mut live) = self.control else {
            return Err("A live filter requires an active instrument");
        };
        let mut found = false;
        for layer in live.layers.iter_mut().flatten() {
            if let Some(crate::voice_graph::Stage::Filter { settings, .. }) =
                layer.graph.stage_mut(module)
            {
                settings.set_cutoff_hz(hz);
                found = true;
            }
        }
        if !found {
            return Err("The filter module is outside the playable signal path");
        }
        self.publish(&Command::Live(live))
    }

    fn publish(&mut self, control: &Command) -> Result<(), &'static str> {
        if *control != self.control {
            self.sink.publish(control)?;
            self.control = *control;
        }
        Ok(())
    }

    pub(crate) fn silence(&mut self) -> Result<(), &'static str> {
        self.publish(&Command::Silence)
    }

    #[cfg(test)]
    pub(crate) fn release(&mut self) -> Result<(), &'static str> {
        let control = match self.control {
            Command::Silence => return Ok(()),
            Command::Live(mut live) => {
                for layer in live.layers.iter_mut().flatten() {
                    layer.note = None;
                }
                if let Voicing::Poly(_, notes) = &mut live.voicing {
                    notes.fill(None);
                }
                Command::Live(live)
            }
            Command::Sequence(sequence) => Command::Sequence(Sequence {
                playing: false,
                ..sequence
            }),
        };
        self.publish(&control)
    }
}

impl ControlSink for Playback {
    fn publish(&mut self, control: &Command) -> Result<(), &'static str> {
        self.apply(control);
        Ok(())
    }
}

impl Controller<Playback> {
    pub(crate) fn render_frame(&mut self) -> [f64; 2] {
        self.sink.next_frame()
    }

    pub(crate) fn note(&mut self, edge: crate::playback::Edge) -> Result<(), &'static str> {
        self.sink
            .note(crate::playback::TimedNote::new(self.sink.frame(), edge))
    }

    pub(crate) fn is_silent(&self) -> bool {
        self.control == Command::Silence
    }

    pub(crate) fn playhead(&self) -> Option<u8> {
        self.sink.playhead()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Command, Control, ControlSink, Controller, OscillatorRequest, SampleRate, VoiceRequest,
    };
    use crate::voice_graph::{Plan, Stage};

    #[derive(Default)]
    struct RecordingSink(Vec<Control>);
    impl ControlSink for RecordingSink {
        fn publish(&mut self, control: &Command) -> Result<(), &'static str> {
            let Command::Live(control) = control else {
                return Err("Expected a live voice in this test");
            };
            self.0.push(control.layers[0].ok_or("Missing first layer")?);
            Ok(())
        }
    }

    #[test]
    fn envelope_parameters_reach_the_published_control() -> Result<(), &'static str> {
        let mut controller = Controller::new(RecordingSink::default(), SampleRate::new(48_000)?)?;
        controller.update(
            &crate::playback::one_layer(VoiceRequest {
                attack_ms: 50.0,
                decay_ms: 120.0,
                sustain: 0.4,
                release_ms: 600.0,
                ..VoiceRequest::default()
            }),
            crate::playback::Voicing::Mono,
            crate::playback::KeyboardLayout::default(),
        )?;
        let expected = super::EnvelopeSettings::new(50.0, 120.0, 0.4, 600.0)?;
        assert_eq!(
            controller.sink.0.last().map(|control| control.envelope),
            Some(expected)
        );
        Ok(())
    }

    #[test]
    fn release_edits_reach_polyphonic_tails_after_note_off() -> Result<(), &'static str> {
        use crate::{
            generator::Note,
            playback::{Edge, KeyboardLayout, LIVE_KEYS, Playback, VoiceCount, Voicing, one_layer},
        };

        let rate = SampleRate::new(48_000)?;
        let mut controller = Controller::new(Playback::new(rate), rate)?;
        let update_release = |controller: &mut Controller<Playback>, release_ms| {
            controller.update(
                &one_layer(VoiceRequest {
                    release_ms,
                    ..VoiceRequest::default()
                }),
                Voicing::Poly(VoiceCount::default(), [None; LIVE_KEYS]),
                KeyboardLayout::default(),
            )
        };
        update_release(&mut controller, 10_000.0)?;
        let chord = [Note::new(60)?, Note::new(67)?];
        for note in chord {
            controller.note(Edge::press(note))?;
        }
        for _ in 0..12_000 {
            controller.render_frame();
        }
        for note in chord {
            controller.note(Edge::Off(note))?;
        }
        let peak = (0..2_400)
            .map(|_| controller.render_frame()[0].abs())
            .fold(0.0, f64::max);
        assert!(peak > 0.02);

        update_release(&mut controller, 1.0)?;
        let peak = (0..120)
            .map(|_| controller.render_frame()[0].abs())
            .fold(0.0, f64::max);
        assert!(
            peak > 0.01,
            "A live edit starts a fade from the sounding level"
        );
        for _ in 0..360 {
            controller.render_frame();
        }
        assert!(
            controller
                .render_frame()
                .into_iter()
                .all(|sample| sample.abs() < f64::EPSILON)
        );
        Ok(())
    }

    #[test]
    fn oscillator_parameters_reach_the_published_control() -> Result<(), &'static str> {
        let mut controller = Controller::new(RecordingSink::default(), SampleRate::new(48_000)?)?;
        controller.update(
            &crate::playback::one_layer(VoiceRequest {
                note: Some(60),
                graph: Plan::oscillator(OscillatorRequest {
                    waveform: super::Waveform::Saw,
                    semitones: -24,
                    detune: 25.0,
                    ..OscillatorRequest::default()
                }),
                ..VoiceRequest::default()
            }),
            crate::playback::Voicing::Mono,
            crate::playback::KeyboardLayout::default(),
        )?;
        let expected = super::OscillatorSettings::new(super::Waveform::Saw, -24, 25.0, 0.5)?;
        let published = controller
            .sink
            .0
            .last()
            .ok_or("Missing oscillator command")?;
        assert!(matches!(
            published.graph.nodes().next().map(|node| node.stage),
            Some(Stage::Oscillator { settings: control, .. }) if control.settings == expected
        ));
        Ok(())
    }

    #[test]
    fn polyphonic_requests_validate_the_whole_chord_and_release_all_notes()
    -> Result<(), &'static str> {
        use crate::playback::{LIVE_KEYS, VoiceCount, Voicing};

        let mut controller = Controller::new(RecordingSink::default(), SampleRate::new(48_000)?)?;
        let voice = VoiceRequest::default();
        let mut notes = [None; LIVE_KEYS];
        notes[..3].copy_from_slice(&[Some(60), Some(64), Some(67)]);
        controller.update(
            &crate::playback::one_layer(voice),
            Voicing::Poly(VoiceCount::default(), notes),
            crate::playback::KeyboardLayout::default(),
        )?;
        let chord = controller.control;
        notes[2] = Some(60);
        assert_eq!(
            controller.update(
                &crate::playback::one_layer(voice),
                Voicing::Poly(VoiceCount::default(), notes),
                crate::playback::KeyboardLayout::default()
            ),
            Err("Duplicate held note")
        );
        notes[2] = Some(128);
        assert!(
            controller
                .update(
                    &crate::playback::one_layer(voice),
                    Voicing::Poly(VoiceCount::default(), notes),
                    crate::playback::KeyboardLayout::default()
                )
                .is_err()
        );
        assert_eq!(controller.control, chord);
        controller.release()?;
        assert!(matches!(
            controller.control,
            Command::Live(super::LiveControl { voicing: Voicing::Poly(_, held), .. })
                if held.iter().all(Option::is_none)
        ));
        Ok(())
    }

    #[test]
    fn commands_validate_atomically_deduplicate_and_release() -> Result<(), &'static str> {
        let mut controller = Controller::new(RecordingSink::default(), SampleRate::new(48_000)?)?;
        let held = VoiceRequest {
            note: Some(69),
            ..VoiceRequest::default()
        };
        controller.update(
            &crate::playback::one_layer(held),
            crate::playback::Voicing::Mono,
            crate::playback::KeyboardLayout::default(),
        )?;
        controller.update(
            &crate::playback::one_layer(held),
            crate::playback::Voicing::Mono,
            crate::playback::KeyboardLayout::default(),
        )?;
        assert_eq!(controller.sink.0.len(), 2);
        let valid = controller.control;
        let invalid_requests: [fn() -> VoiceRequest; 9] = [
            || VoiceRequest {
                note: Some(255),
                ..VoiceRequest::default()
            },
            || VoiceRequest {
                note: Some(60),
                graph: Plan::oscillator(OscillatorRequest {
                    level_db: f32::NAN,
                    ..OscillatorRequest::default()
                }),
                ..VoiceRequest::default()
            },
            || VoiceRequest {
                attack_ms: 0.0,
                ..VoiceRequest::default()
            },
            || VoiceRequest {
                decay_ms: f32::NAN,
                ..VoiceRequest::default()
            },
            || VoiceRequest {
                sustain: 2.0,
                ..VoiceRequest::default()
            },
            || VoiceRequest {
                release_ms: 10_001.0,
                ..VoiceRequest::default()
            },
            || VoiceRequest {
                note: Some(69),
                graph: Plan::oscillator(OscillatorRequest {
                    semitones: 48,
                    ..OscillatorRequest::default()
                }),
                ..VoiceRequest::default()
            },
            || VoiceRequest {
                note: Some(69),
                graph: Plan::oscillator(OscillatorRequest {
                    detune: f32::NAN,
                    ..OscillatorRequest::default()
                }),
                ..VoiceRequest::default()
            },
            || VoiceRequest {
                note: Some(127),
                graph: Plan::oscillator(OscillatorRequest {
                    semitones: 36,
                    ..OscillatorRequest::default()
                }),
                ..VoiceRequest::default()
            },
        ];
        for request in invalid_requests {
            assert!(
                controller
                    .update(
                        &crate::playback::one_layer(request()),
                        crate::playback::Voicing::Mono,
                        crate::playback::KeyboardLayout::default()
                    )
                    .is_err()
            );
        }
        assert_eq!(controller.control, valid);
        assert_eq!(controller.sink.0.len(), 2);
        controller.release()?;
        assert!(matches!(
            controller.control,
            Command::Live(super::LiveControl {
                layers: [Some(Control { note: None, .. }), ..],
                ..
            })
        ));
        assert_eq!(controller.sink.0.len(), 3);
        controller.release()?;
        assert_eq!(controller.sink.0.len(), 3);
        Ok(())
    }
}
