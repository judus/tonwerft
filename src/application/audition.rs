//! Compiles reachable instrument modules from the authored connections before playback.

use super::{
    FilterRequest, LfoRequest, OscillatorRequest, OutputRequest, PitchRequest, PlaybackRequest,
    SequenceRequest, VoiceRequest,
};
use crate::{
    effects::Settings as EffectSettings,
    envelope::EnvelopeSettings,
    filter::{KeyTracking, MAX_CUTOFF_OCTAVES},
    instrument::Endpoint,
    oscillator::{MAX_PITCH_OFFSET_SEMITONES, MAX_PULSE_WIDTH_POINTS},
    performance::Wheels,
    pitch_sweep::PitchSweep,
    playback::{
        KeyboardLayout, LIVE_KEYS, LayerSet, STEREO_INPUTS, VoiceCount, Voicing, one_layer,
    },
    sequencer::Pattern,
    voice_graph::{
        MAX_STAGES, MONO_INPUTS, Modulation, ModulationMix, ModulationSource, Plan,
        STAGE_LIMIT_ERROR, SWITCH_OUTPUTS, Stage, SwitchInput,
    },
};

pub(crate) const FILTER_TRACKING_INPUT: usize = 2;
pub(crate) const OSCILLATOR_CYCLE_OUTPUT: usize = 1;
pub(crate) const OSCILLATOR_MOD_OUTPUT: usize = 2;
pub(crate) const OSCILLATOR_PITCH_OFFSET_INPUT: usize = 2;
pub(crate) const OSCILLATOR_SYNC_INPUT: usize = 4;

#[derive(Clone, Copy)]
pub(crate) enum Module {
    Keyboard,
    NoteToPitch(crate::instrument::TuningParameters),
    Sequencer,
    PitchSweep(PitchSweep),
    Percussion(crate::percussion::Settings),
    Oscillator(OscillatorRequest),
    MonoMixer([f32; MONO_INPUTS]),
    Noise,
    Envelope(EnvelopeSettings),
    Lfo(LfoRequest),
    RoutingSwitch([bool; SWITCH_OUTPUTS]),
    ControlMixer,
    Filter(FilterRequest, KeyTracking),
    LevelPan(OutputRequest),
    StereoEffect(EffectSettings),
    Master,
    Mixer,
    Unsupported,
}

#[derive(Clone, Copy)]
pub(crate) struct Route {
    pub(crate) from: Endpoint,
    pub(crate) to: Endpoint,
    pub(crate) depth: Option<f32>,
}

pub(crate) struct Patch {
    pub(crate) modules: Vec<Module>,
    pub(crate) routes: Vec<Route>,
}

#[derive(Default)]
struct ModulationInputs<const N: usize> {
    wheels: Wheels,
    control: ModulationMix<N>,
}

#[derive(Clone, Copy)]
enum Destination {
    Pitch,
    Cutoff,
    PulseWidth,
    ControlMix,
    LfoDepth,
    Gain,
}

impl Destination {
    const fn maximum(self) -> f32 {
        match self {
            Self::Pitch => MAX_PITCH_OFFSET_SEMITONES,
            Self::Cutoff => MAX_CUTOFF_OCTAVES,
            Self::PulseWidth => MAX_PULSE_WIDTH_POINTS,
            Self::ControlMix | Self::LfoDepth | Self::Gain => 1.0,
        }
    }

    const fn source_error(self) -> &'static str {
        match self {
            Self::Pitch => "Pitch offset needs a modulation output or Keyboard wheel.",
            Self::Cutoff => "Cutoff needs a modulation output or Keyboard wheel.",
            Self::ControlMix => "Control mixer needs a modulation output or Keyboard wheel.",
            Self::LfoDepth => "LFO depth needs a modulation output or Keyboard wheel.",
            Self::Gain => "Gain modulation needs a modulation output or Keyboard wheel.",
            Self::PulseWidth => {
                "Pulse width needs an LFO, Envelope, or oscillator modulation output."
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct StereoEffect {
    pub(crate) node: usize,
    pub(crate) settings: EffectSettings,
}

pub(crate) struct Jam {
    pub(crate) effects: Vec<StereoEffect>,
    pub(crate) sequencer: usize,
    bass: Option<Voice>,
    kick: Option<Voice>,
}

impl Jam {
    #[cfg(feature = "desktop")]
    pub(crate) fn has_local_output(&self, routes: [Option<usize>; 2]) -> bool {
        [self.bass.is_some(), self.kick.is_some()]
            .into_iter()
            .zip(routes)
            .any(|(has_voice, target)| has_voice && target.is_none())
    }

    pub(crate) fn request(
        &self,
        pattern: Pattern,
        playing: bool,
        wheels: Wheels,
    ) -> Result<SequenceRequest, &'static str> {
        let bass = self
            .bass
            .as_ref()
            .map(|voice| voice.request(None, wheels))
            .transpose()?;
        let kick = self
            .kick
            .as_ref()
            .map(|voice| voice.request(Some(36), wheels))
            .transpose()?;
        Ok(SequenceRequest {
            playing,
            pattern,
            bass,
            kick,
        })
    }
}

type AuthoredPlan = Plan<(OscillatorRequest, Wheels), (FilterRequest, Wheels)>;
type AuthoredStage = Stage<(OscillatorRequest, Wheels), (FilterRequest, Wheels)>;

pub(crate) struct Voice {
    envelope: EnvelopeSettings,
    output: OutputRequest,
    audio: AuthoredPlan,
}

pub(crate) struct KeyboardInstrument {
    pub(crate) layers: LayerSet<Voice>,
    pub(crate) effects: Vec<StereoEffect>,
}

impl KeyboardInstrument {
    #[cfg(feature = "desktop")]
    pub(crate) fn has_two_layers(&self) -> bool {
        self.layers[0].is_some() && self.layers[1].is_some()
    }

    pub(crate) fn live_request(
        &self,
        held: &[u8],
        primary_note: Option<u8>,
        voices: VoiceCount,
        keyboard: KeyboardLayout,
        wheels: Wheels,
    ) -> Result<PlaybackRequest, &'static str> {
        let (note, voicing) = if voices.get() > 1 {
            let mut notes = [None; LIVE_KEYS];
            for (slot, note) in notes.iter_mut().zip(
                held.iter()
                    .copied()
                    .filter(|&note| Some(note) != primary_note)
                    .chain(primary_note),
            ) {
                *slot = Some(note);
            }
            (None, Voicing::Poly(voices, notes))
        } else {
            (primary_note, Voicing::Mono)
        };
        Ok(PlaybackRequest::Live(
            self.request(note, wheels)?,
            voicing,
            keyboard,
        ))
    }

    pub(crate) fn request(
        &self,
        note: Option<u8>,
        wheels: Wheels,
    ) -> Result<LayerSet<VoiceRequest>, &'static str> {
        let mut layers = [None; STEREO_INPUTS];
        for (request, layer) in layers.iter_mut().zip(&self.layers) {
            *request = layer
                .as_ref()
                .map(|voice| voice.request(note, wheels))
                .transpose()?;
        }
        Ok(layers)
    }
}

impl Voice {
    pub(crate) fn request(
        &self,
        note: Option<u8>,
        wheels: Wheels,
    ) -> Result<VoiceRequest, &'static str> {
        Ok(VoiceRequest {
            note,
            attack_ms: self.envelope.attack_ms(),
            decay_ms: self.envelope.decay_ms(),
            sustain: self.envelope.sustain(),
            release_ms: self.envelope.release_ms(),
            envelope_curve: self.envelope.curve,
            envelope_one_shot: self.envelope.one_shot,
            output: self.output,
            wheels,
            graph: self.audio.try_map(
                |(source, wheel_depths)| {
                    Ok(OscillatorRequest {
                        wheel_depths,
                        ..source
                    })
                },
                |(source, wheel_depths)| {
                    Ok(FilterRequest {
                        wheel_depths,
                        ..source
                    })
                },
            )?,
        })
    }
}

#[derive(Clone, Copy)]
enum Visit {
    Unvisited,
    Visiting,
    Compiled(CompiledStage),
}

#[derive(Clone, Copy)]
struct CompiledStage {
    index: usize,
    audio_rate: bool,
}

struct Compiler<'a> {
    patch: &'a Patch,
    gate: Endpoint,
    keyboard: Option<usize>,
    audio: AuthoredPlan,
    visits: Vec<Visit>,
    remaining: usize,
}

impl Compiler<'_> {
    fn compile(&mut self, node: usize) -> Result<CompiledStage, &'static str> {
        match self.visits[node] {
            Visit::Visiting => return Err("Instrument connections form a cycle"),
            Visit::Compiled(index) => return Ok(index),
            Visit::Unvisited => {}
        }
        if self.remaining == 0 {
            return Err(STAGE_LIMIT_ERROR);
        }
        self.remaining -= 1;
        self.visits[node] = Visit::Visiting;
        let stage = match self.patch.modules[node] {
            Module::Oscillator(source) => self.oscillator(node, source)?,
            Module::Percussion(settings) => self.percussion(node, settings)?,
            Module::Lfo(lfo) => self.lfo(node, lfo)?,
            Module::ControlMixer => self.control_mix(node)?,
            Module::RoutingSwitch(enabled) => Stage::RoutingSwitch {
                input: self.switch_input(node)?,
                enabled,
            },
            Module::Envelope(settings) => {
                if self.patch.source(node, 0) != Some(self.gate) {
                    return Err("Modulation and amplitude Envelopes must share a gate.");
                }
                Stage::Envelope(settings)
            }
            Module::Filter(filter, tracking) => {
                let source = self
                    .patch
                    .source(node, 0)
                    .ok_or("Connect audio to Filter.")?;
                let input = self.compile(source.node)?.index;
                let modulation = self.modulation(node, 1, Destination::Cutoff)?;
                let tracking = match self.patch.source(node, FILTER_TRACKING_INPUT) {
                    Some(source)
                        if self.gate.port == 1
                            && source
                                == (Endpoint {
                                    node: self.gate.node,
                                    port: 0,
                                }) =>
                    {
                        tracking
                    }
                    Some(_) => {
                        return Err(
                            "Filter key tracking needs notes from the same source as its gate.",
                        );
                    }
                    None => KeyTracking::Off,
                };
                Stage::Filter {
                    input,
                    settings: (filter, modulation.wheels),
                    cutoff_modulation: modulation.control,
                    tracking,
                }
            }
            Module::Noise => Stage::Noise,
            Module::MonoMixer(gains) => {
                if gains.iter().any(|gain| !(0.0..=1.0).contains(gain)) {
                    return Err("Mono mixer gains must be between 0 and 100%");
                }
                let mut inputs = [None; MONO_INPUTS];
                for (port, input) in inputs.iter_mut().enumerate() {
                    if let Some(source) = self.patch.source(node, port) {
                        *input = Some(self.compile(source.node)?.index);
                    }
                }
                if inputs.iter().all(Option::is_none) {
                    return Err("Connect at least one audio source to Mono mixer.");
                }
                Stage::Sum {
                    inputs,
                    gains: gains.map(f64::from),
                }
            }
            _ => {
                return Err("Connect an audio source, Mono mixer or Filter to this audio path.");
            }
        };
        let audio_rate = match stage {
            Stage::Oscillator { .. } => true,
            Stage::ControlMix { inputs, .. } => inputs.has_audio_rate(),
            Stage::Lfo { depth, .. } => depth.has_audio_rate(),
            Stage::RoutingSwitch { input, .. } => input.audio_rate(),
            _ => false,
        };
        let compiled = CompiledStage {
            index: self.audio.push(node, stage)?,
            audio_rate,
        };
        self.visits[node] = Visit::Compiled(compiled);
        Ok(compiled)
    }

    fn percussion(
        &mut self,
        node: usize,
        settings: crate::percussion::Settings,
    ) -> Result<AuthoredStage, &'static str> {
        if self.patch.source(node, 0) != Some(self.gate) {
            return Err("Percussion source and its amplitude envelope need the same trigger.");
        }
        let pitch = self.modulation(node, 1, Destination::Pitch)?;
        Ok(Stage::Percussion {
            settings,
            modulation: pitch.control,
            wheels: pitch.wheels,
        })
    }

    fn lfo(&mut self, node: usize, lfo: LfoRequest) -> Result<AuthoredStage, &'static str> {
        if self.patch.source(node, 0).is_some() {
            return Err("The playable LFO uses its own Rate knob.");
        }
        let depth = self.modulation(node, 1, Destination::LfoDepth)?;
        Ok(Stage::Lfo {
            settings: lfo.prepare()?,
            depth: depth.control,
            wheels: depth.wheels,
        })
    }

    fn control_mix(&mut self, node: usize) -> Result<AuthoredStage, &'static str> {
        if self.patch.source(node, 0).is_none() {
            return Err("Connect at least one control source to Control mixer.");
        }
        let sources = self.modulation(node, 0, Destination::ControlMix)?;
        Ok(Stage::ControlMix {
            inputs: sources.control,
            wheels: sources.wheels,
        })
    }

    fn switch_input(&mut self, node: usize) -> Result<SwitchInput, &'static str> {
        let source = self
            .patch
            .source(node, 0)
            .ok_or("Connect a control source to Routing switch.")?;
        match self.wheel_input(source) {
            Some(input) => Ok(input),
            None => self.modulation_source(source).map(SwitchInput::Signal),
        }
    }

    fn wheel_input(&self, endpoint: Endpoint) -> Option<SwitchInput> {
        if !matches!(
            self.patch.modules.get(endpoint.node),
            Some(Module::Keyboard)
        ) || self
            .keyboard
            .is_some_and(|keyboard| keyboard != endpoint.node)
        {
            return None;
        }
        match endpoint.port {
            2 => Some(SwitchInput::Bend),
            3 => Some(SwitchInput::ModWheel),
            _ => None,
        }
    }

    fn modulation_source(&mut self, endpoint: Endpoint) -> Result<ModulationSource, &'static str> {
        let output = match (self.patch.modules.get(endpoint.node), endpoint.port) {
            (Some(Module::Envelope(_) | Module::ControlMixer), 0)
            | (Some(Module::Oscillator(_)), OSCILLATOR_MOD_OUTPUT) => 0,
            (Some(Module::Lfo(_)), port @ (0 | 1)) | (Some(Module::Percussion(_)), port @ 1) => {
                port
            }
            (Some(Module::RoutingSwitch(_)), port) if port < SWITCH_OUTPUTS => port,
            _ => {
                return Err(
                    "Use a control output from an LFO, Envelope, Oscillator, Control mixer or Routing switch.",
                );
            }
        };
        let source = self.compile(endpoint.node)?;
        ModulationSource::new(source.index, output, source.audio_rate)
    }

    fn oscillator(
        &mut self,
        node: usize,
        source: OscillatorRequest,
    ) -> Result<AuthoredStage, &'static str> {
        if self.patch.source(node, 1).is_some() {
            return Err("Phase modulation cables are still part of the routing study.");
        }
        let pitch = if let Some(tuning) = self.patch.source(node, 0) {
            let input = self.patch.source(tuning.node, 0);
            match self.patch.modules.get(tuning.node) {
                Some(Module::NoteToPitch(tuning))
                    if self.gate.port == 1
                        && input
                            == Some(Endpoint {
                                node: self.gate.node,
                                port: 0,
                            }) =>
                {
                    PitchRequest::Note {
                        ratio: crate::oscillator::semitone_ratio(f64::from(tuning.cents) / 100.0),
                        glide_ms: tuning.glide_ms,
                    }
                }
                Some(Module::PitchSweep(sweep)) if input == Some(self.gate) => {
                    PitchRequest::Sweep(*sweep)
                }
                Some(Module::PitchSweep(_)) => {
                    return Err("Pitch sweep and Envelope must share a gate.");
                }
                _ => {
                    return Err(
                        "Connect Note to pitch from the same note source, or use a Pitch sweep.",
                    );
                }
            }
        } else {
            source.pitch
        };
        let pitch_modulation =
            self.modulation(node, OSCILLATOR_PITCH_OFFSET_INPUT, Destination::Pitch)?;
        let width_modulation = self.modulation(node, 3, Destination::PulseWidth)?.control;
        let sync_source = self
            .patch
            .source(node, OSCILLATOR_SYNC_INPUT)
            .map(|sync| {
                if sync.port != OSCILLATOR_CYCLE_OUTPUT
                    || !matches!(
                        self.patch.modules.get(sync.node),
                        Some(Module::Oscillator(_))
                    )
                {
                    return Err("Connect an oscillator Cycle out to Sync in.");
                }
                u8::try_from(self.compile(sync.node)?.index).map_err(|_| STAGE_LIMIT_ERROR)
            })
            .transpose()?;
        Ok(Stage::Oscillator {
            settings: (
                OscillatorRequest { pitch, ..source },
                pitch_modulation.wheels,
            ),
            pitch_modulation: pitch_modulation.control,
            width_modulation,
            sync_source,
        })
    }

    fn modulation<const N: usize>(
        &mut self,
        node: usize,
        port: usize,
        destination: Destination,
    ) -> Result<ModulationInputs<N>, &'static str> {
        let mut modulation = ModulationInputs::default();
        let mut keyboard = self.keyboard;
        let patch = self.patch;
        for route in patch
            .routes
            .iter()
            .filter(|route| route.to == Endpoint { node, port })
        {
            let depth = route.depth.ok_or("A modulation cable needs an amount.")?;
            let maximum = destination.maximum();
            if !(-maximum..=maximum).contains(&depth) {
                return Err("Modulation cable amount is out of range for its destination.");
            }
            match (patch.modules.get(route.from.node), route.from.port) {
                (Some(Module::Keyboard), port @ (2 | 3))
                    if !matches!(destination, Destination::PulseWidth)
                        && keyboard.is_none_or(|node| node == route.from.node) =>
                {
                    keyboard = Some(route.from.node);
                    if port == 2 {
                        modulation.wheels.bend = depth;
                    } else {
                        modulation.wheels.modulation = depth;
                    }
                    continue;
                }
                (Some(Module::Keyboard), _) => return Err(destination.source_error()),
                _ => {}
            }
            let source = self.modulation_source(route.from)?;
            modulation.control.push(Modulation::new(source, depth))?;
        }
        Ok(modulation)
    }
}

impl Patch {
    /// Compile the keyboard layers connected to the master.
    pub(crate) fn prepare(&self) -> Result<KeyboardInstrument, &'static str> {
        let (source, effects) = self.stereo_output()?;
        if !matches!(self.modules.get(source.node), Some(Module::Mixer)) {
            let (voice, _) = self.keyboard_voice(source.node)?;
            return Ok(KeyboardInstrument {
                layers: one_layer(voice),
                effects,
            });
        }

        let mut keyboard = None;
        let mut layers: LayerSet<Voice> = [const { None }; STEREO_INPUTS];
        for (port, layer) in layers.iter_mut().enumerate() {
            if let Some(input) = self.source(source.node, port) {
                let (voice, gate) = self.keyboard_voice(input.node)?;
                if keyboard.is_some_and(|keyboard| keyboard != gate.node) {
                    return Err("Keyboard layers must use the same Keyboard.");
                }
                keyboard = Some(gate.node);
                *layer = Some(voice);
            }
        }
        if keyboard.is_none() {
            return Err("Connect a Level / pan to Stereo mixer.");
        }
        Ok(KeyboardInstrument { layers, effects })
    }

    fn keyboard_voice(&self, level: usize) -> Result<(Voice, Endpoint), &'static str> {
        let (voice, gate) = self.voice(level)?;
        if !matches!(self.modules.get(gate.node), Some(Module::Keyboard)) {
            return Err("The playable Keyboard patch needs a Keyboard gate.");
        }
        Ok((voice, gate))
    }

    pub(crate) fn prepare_jam(&self) -> Result<Jam, &'static str> {
        if matches!(self.modules.as_slice(), [Module::Sequencer]) && self.routes.is_empty() {
            return Ok(Jam {
                effects: Vec::new(),
                sequencer: 0,
                bass: None,
                kick: None,
            });
        }
        let (mixer, effects) = self.stereo_output()?;
        if !matches!(self.modules.get(mixer.node), Some(Module::Mixer)) {
            return Err("Connect the sequenced voices to Stereo mixer, then Master output.");
        }
        let mut sequencer = None;
        let mut bass = None;
        let mut kick = None;
        for port in 0..STEREO_INPUTS {
            let Some(source) = self.source(mixer.node, port) else {
                continue;
            };
            let (voice, gate) = self.voice(source.node)?;
            if !matches!(self.modules.get(gate.node), Some(Module::Sequencer))
                || sequencer.is_some_and(|index| index != gate.node)
            {
                return Err("Each sequenced voice needs a gate from the same Step sequencer.");
            }
            sequencer = Some(gate.node);
            let lane = if gate.port == 1 { &mut bass } else { &mut kick };
            if lane.replace(voice).is_some() {
                return Err("Connect at most one voice to each sequencer lane.");
            }
        }
        Ok(Jam {
            effects,
            sequencer: sequencer.ok_or("Connect at least one sequenced voice to Stereo mixer.")?,
            bass,
            kick,
        })
    }

    fn stereo_output(&self) -> Result<(Endpoint, Vec<StereoEffect>), &'static str> {
        let mut source = self.master_source()?;
        let mut effects: Vec<StereoEffect> = Vec::new();
        while let Some(Module::StereoEffect(settings)) = self.modules.get(source.node) {
            if effects.iter().any(|stage| stage.node == source.node) {
                return Err("Stereo effects form a cycle");
            }
            effects.push(StereoEffect {
                node: source.node,
                settings: settings.validate()?,
            });
            source = self
                .source(source.node, 0)
                .ok_or("Connect a stereo signal to the effect input")?;
        }
        effects.reverse();
        Ok((source, effects))
    }

    fn master_source(&self) -> Result<Endpoint, &'static str> {
        let mut outputs = self
            .modules
            .iter()
            .enumerate()
            .filter_map(|(node, module)| {
                matches!(module, Module::Master)
                    .then(|| self.source(node, 0))
                    .flatten()
            });
        let Some(source) = outputs.next() else {
            return Err("Connect Level / pan or Stereo mixer to Master output.");
        };
        if outputs.next().is_some() {
            return Err("Connect a single Master output for playback.");
        }
        Ok(source)
    }

    fn voice(&self, level: usize) -> Result<(Voice, Endpoint), &'static str> {
        let Some(Module::LevelPan(output)) = self.modules.get(level) else {
            return Err("A playable audio voice ends with Level / pan.");
        };
        let envelope = self
            .source(level, 1)
            .ok_or("Connect an Envelope to Level / pan.")?;
        let Some(Module::Envelope(settings)) = self.modules.get(envelope.node) else {
            return Err("The Level / pan envelope input requires an Envelope.");
        };
        let gate = self
            .source(envelope.node, 0)
            .ok_or("Connect a Keyboard or sequencer gate to the Envelope.")?;
        let keyboard = match (self.modules.get(gate.node), gate.port) {
            (Some(Module::Keyboard), 1) => Some(gate.node),
            (Some(Module::Sequencer), 1 | 2) => None,
            _ => return Err("The Envelope needs a Keyboard or sequencer gate."),
        };
        let audio = self
            .source(level, 0)
            .ok_or("Connect audio to Level / pan.")?;
        let mut compiler = Compiler {
            patch: self,
            gate,
            keyboard,
            audio: Plan::empty(),
            visits: vec![Visit::Unvisited; self.modules.len()],
            remaining: MAX_STAGES,
        };
        let input = compiler.compile(audio.node)?.index;
        if self.source(level, 2).is_some() {
            let gain = compiler.modulation(level, 2, Destination::Gain)?;
            compiler.audio.push(
                level,
                Stage::Gain {
                    input,
                    modulation: gain.control,
                    wheels: gain.wheels,
                },
            )?;
        }
        Ok((
            Voice {
                envelope: *settings,
                output: *output,
                audio: compiler.audio,
            },
            gate,
        ))
    }

    fn source(&self, node: usize, port: usize) -> Option<Endpoint> {
        self.routes
            .iter()
            .find(|route| route.to == Endpoint { node, port })
            .map(|route| route.from)
    }
}
