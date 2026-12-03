//! The instrument graph, independent of editor layout and native I/O.
#[cfg(feature = "desktop")]
pub(crate) mod controls;
mod device_specs;
pub(crate) mod document;
mod parameters;
#[cfg(feature = "desktop")]
pub(crate) mod patch;
mod prepare;
use crate::effects::{Kind as EffectKind, Settings as EffectSettings};
use crate::playback::{KeyboardLayout, VoiceCount};
use crate::voice_graph::{MONO_INPUTS, SWITCH_OUTPUTS};
pub(crate) use parameters::*;
pub(crate) use prepare::Prepared;
#[cfg(feature = "desktop")]
pub(crate) const DEFAULT_MIXER_GAIN: f32 = 0.7;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signal {
    Note,
    Gate,
    Control,
    Hertz,
    Sync,
    Audio,
    Stereo,
}

pub(crate) struct Port {
    pub(crate) label: &'static str,
    pub(crate) signal: Signal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum ModuleKind {
    // These values participate in the identity of legacy instrument files.
    Keyboard = 0,
    Sequencer = 1,
    Mapping = 2,
    NoteToPitch = 3,
    Envelope = 4,
    Lfo = 5,
    RoutingSwitch = 6,
    ControlMixer = 7,
    Oscillator = 8,
    GatePulse = 9,
    PitchSweep = 10,
    Percussion = 11,
    Noise = 12,
    Filter = 13,
    LevelPan = 14,
    MonoMixer = 15,
    Mixer = 16,
    Effects = 17,
    Master = 18,
    Delay = 19,
    Reverb = 20,
    Chorus = 21,
    Compressor = 22,
}

struct Ports {
    pub(crate) inputs: &'static [Port],
    pub(crate) outputs: &'static [Port],
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(
    tag = "type",
    content = "settings",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub(crate) enum ModuleSettings {
    Keyboard,
    Sequencer(crate::sequencer::Pattern),
    Mapping,
    NoteToPitch(TuningParameters),
    Envelope(EnvelopeParameters),
    Lfo(LfoParameters),
    RoutingSwitch([bool; SWITCH_OUTPUTS]),
    ControlMixer,
    Oscillator(OscillatorParameters),
    GatePulse,
    PitchSweep(crate::pitch_sweep::PitchSweep),
    Percussion(crate::percussion::Settings),
    Noise,
    Filter(FilterParameters),
    LevelPan { level: f32, pan: f32 },
    MonoMixer([f32; MONO_INPUTS]),
    Mixer,
    Effects,
    StereoEffect(EffectSettings),
    Master,
}

impl ModuleSettings {
    pub(crate) const fn kind(&self) -> ModuleKind {
        match self {
            Self::Keyboard => ModuleKind::Keyboard,
            Self::Sequencer(_) => ModuleKind::Sequencer,
            Self::Mapping => ModuleKind::Mapping,
            Self::NoteToPitch(_) => ModuleKind::NoteToPitch,
            Self::Envelope(_) => ModuleKind::Envelope,
            Self::Lfo(_) => ModuleKind::Lfo,
            Self::RoutingSwitch(_) => ModuleKind::RoutingSwitch,
            Self::ControlMixer => ModuleKind::ControlMixer,
            Self::Oscillator(_) => ModuleKind::Oscillator,
            Self::GatePulse => ModuleKind::GatePulse,
            Self::PitchSweep(_) => ModuleKind::PitchSweep,
            Self::Percussion(_) => ModuleKind::Percussion,
            Self::Noise => ModuleKind::Noise,
            Self::Filter(_) => ModuleKind::Filter,
            Self::LevelPan { .. } => ModuleKind::LevelPan,
            Self::MonoMixer(_) => ModuleKind::MonoMixer,
            Self::Mixer => ModuleKind::Mixer,
            Self::Effects => ModuleKind::Effects,
            Self::StereoEffect(settings) => ModuleKind::for_effect(settings.kind),
            Self::Master => ModuleKind::Master,
        }
    }
}

impl ModuleKind {
    pub(crate) const fn for_effect(kind: EffectKind) -> Self {
        match kind {
            EffectKind::Delay => Self::Delay,
            EffectKind::Reverb => Self::Reverb,
            EffectKind::Chorus => Self::Chorus,
            EffectKind::Compressor => Self::Compressor,
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) const ALL: [Self; 22] = [
        Self::Keyboard,
        Self::Sequencer,
        Self::Mapping,
        Self::NoteToPitch,
        Self::Envelope,
        Self::Lfo,
        Self::RoutingSwitch,
        Self::ControlMixer,
        Self::Oscillator,
        Self::GatePulse,
        Self::PitchSweep,
        Self::Percussion,
        Self::Noise,
        Self::Filter,
        Self::LevelPan,
        Self::MonoMixer,
        Self::Mixer,
        Self::Delay,
        Self::Reverb,
        Self::Chorus,
        Self::Compressor,
        Self::Master,
    ];

    const fn spec(self) -> Ports {
        use Signal::{Control, Gate, Hertz, Note};
        match self {
            Self::Keyboard => Ports {
                inputs: &[],
                outputs: &[
                    Port {
                        label: "Note",
                        signal: Note,
                    },
                    Port {
                        label: "Gate",
                        signal: Gate,
                    },
                    Port {
                        label: "Pitch Bend",
                        signal: Control,
                    },
                    Port {
                        label: "Mod Wheel (CC 1)",
                        signal: Control,
                    },
                ],
            },
            Self::Sequencer => device_specs::SEQUENCER,
            Self::NoteToPitch => device_specs::NOTE_TO_PITCH,
            Self::Mapping => Ports {
                inputs: &[Port {
                    label: "Note",
                    signal: Note,
                }],
                outputs: &[Port {
                    label: "Rate · Hz",
                    signal: Hertz,
                }],
            },
            Self::Envelope => Ports {
                inputs: &[Port {
                    label: "Gate",
                    signal: Gate,
                }],
                outputs: &[Port {
                    label: "Value · 0…1",
                    signal: Control,
                }],
            },
            Self::Lfo => Ports {
                inputs: &[
                    Port {
                        label: "Rate · Hz",
                        signal: Hertz,
                    },
                    Port {
                        label: "Depth",
                        signal: Control,
                    },
                ],
                outputs: &[
                    Port {
                        label: "Value",
                        signal: Control,
                    },
                    Port {
                        label: "Sample & hold",
                        signal: Control,
                    },
                ],
            },
            Self::RoutingSwitch => device_specs::ROUTING_SWITCH,
            Self::ControlMixer => device_specs::CONTROL_MIXER,
            Self::Oscillator => device_specs::OSCILLATOR,
            Self::GatePulse => device_specs::GATE_PULSE,
            Self::PitchSweep => device_specs::PITCH_SWEEP,
            Self::Percussion => device_specs::PERCUSSION,
            Self::Noise => device_specs::NOISE,
            Self::Filter => device_specs::FILTER,
            Self::LevelPan => device_specs::LEVEL_PAN,
            Self::MonoMixer => device_specs::MONO_MIXER,
            Self::Mixer => device_specs::MIXER,
            Self::Effects => device_specs::EFFECTS,
            Self::Delay | Self::Reverb | Self::Chorus | Self::Compressor => {
                device_specs::STEREO_EFFECT
            }
            Self::Master => device_specs::MASTER,
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn defaults(self) -> ModuleSettings {
        match self {
            Self::Envelope => ModuleSettings::Envelope(EnvelopeParameters::default()),
            Self::Lfo => ModuleSettings::Lfo(LfoParameters::default()),
            Self::RoutingSwitch => ModuleSettings::RoutingSwitch([false; SWITCH_OUTPUTS]),
            Self::ControlMixer => ModuleSettings::ControlMixer,
            Self::Oscillator => ModuleSettings::Oscillator(OscillatorParameters::default()),
            Self::Keyboard => ModuleSettings::Keyboard,
            Self::Sequencer => ModuleSettings::Sequencer(crate::sequencer::Pattern::default()),
            Self::Mapping => ModuleSettings::Mapping,
            Self::NoteToPitch => ModuleSettings::NoteToPitch(TuningParameters::default()),
            Self::GatePulse => ModuleSettings::GatePulse,
            Self::PitchSweep => {
                ModuleSettings::PitchSweep(crate::pitch_sweep::PitchSweep::default())
            }
            Self::Percussion => ModuleSettings::Percussion(crate::percussion::Settings::default()),
            Self::Noise => ModuleSettings::Noise,
            Self::Filter => ModuleSettings::Filter(FilterParameters::default()),
            Self::LevelPan => ModuleSettings::LevelPan {
                level: 1.0,
                pan: 0.5,
            },
            Self::MonoMixer => ModuleSettings::MonoMixer([DEFAULT_MIXER_GAIN; MONO_INPUTS]),
            Self::Mixer => ModuleSettings::Mixer,
            Self::Effects => ModuleSettings::Effects,
            Self::Delay => ModuleSettings::StereoEffect(EffectSettings::new(EffectKind::Delay)),
            Self::Reverb => ModuleSettings::StereoEffect(EffectSettings::new(EffectKind::Reverb)),
            Self::Chorus => ModuleSettings::StereoEffect(EffectSettings::new(EffectKind::Chorus)),
            Self::Compressor => {
                ModuleSettings::StereoEffect(EffectSettings::new(EffectKind::Compressor))
            }
            Self::Master => ModuleSettings::Master,
        }
    }

    pub(crate) fn initial_amount(self, input: usize) -> Option<Amount> {
        match (self, input) {
            (Self::Lfo, 1) | (Self::ControlMixer, 0) | (Self::LevelPan, 2) => Some(Amount {
                value: 1.0,
                maximum: 1.0,
                unit: "×",
            }),
            (Self::Oscillator, 1) => Some(Amount {
                value: 1.5,
                maximum: 6.0,
                unit: "rad",
            }),
            (Self::Oscillator, 2) | (Self::Percussion, 1) => Some(Amount {
                value: 0.0,
                maximum: crate::oscillator::MAX_PITCH_OFFSET_SEMITONES,
                unit: "st",
            }),
            (Self::Oscillator, 3) => Some(Amount {
                value: 15.0,
                maximum: crate::oscillator::MAX_PULSE_WIDTH_POINTS,
                unit: "pp",
            }),
            (Self::Filter, 1) => Some(Amount {
                value: 0.0,
                maximum: crate::filter::MAX_CUTOFF_OCTAVES,
                unit: "oct",
            }),
            (Self::Effects, 1) => Some(Amount {
                value: 0.0,
                maximum: 70.0,
                unit: "%",
            }),
            _ => None,
        }
    }

    pub(crate) const fn accepts_multiple(self, input: usize) -> bool {
        matches!(
            (self, input),
            (Self::ControlMixer, 0)
                | (Self::Oscillator | Self::LevelPan, 2)
                | (Self::Percussion | Self::Filter | Self::Effects, 1)
        )
    }

    pub(crate) fn ports(self, output: bool) -> &'static [Port] {
        let spec = self.spec();
        if output { spec.outputs } else { spec.inputs }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Endpoint {
    pub(crate) node: usize,
    pub(crate) port: usize,
}

#[derive(Clone, PartialEq)]
pub(crate) struct Amount {
    pub(crate) value: f32,
    pub(crate) maximum: f32,
    pub(crate) unit: &'static str,
}

#[derive(Clone, PartialEq)]
pub(crate) struct Connection {
    pub(crate) source: Endpoint,
    pub(crate) target: Endpoint,
    pub(crate) amount: Option<Amount>,
}

/// The authored signal graph and voice configuration.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct InstrumentGraph {
    pub(crate) voices: VoiceCount,
    pub(crate) keyboard: KeyboardLayout,
    pub(crate) modules: Vec<ModuleSettings>,
    pub(crate) cables: Vec<Connection>,
}

#[cfg(feature = "desktop")]
impl InstrumentGraph {
    pub(crate) fn kind(&self, node: usize) -> ModuleKind {
        self.modules[node].kind()
    }

    pub(crate) fn incoming(&self, target: Endpoint) -> Option<usize> {
        self.cables.iter().position(|cable| cable.target == target)
    }

    pub(crate) fn connection(&self, source: Endpoint, target: Endpoint) -> Option<usize> {
        self.cables
            .iter()
            .position(|cable| cable.source == source && cable.target == target)
    }

    /// The editor can replace an occupied single-input connection in place.
    pub(crate) fn connect(&mut self, source: Endpoint, target: Endpoint) -> (usize, bool) {
        if let Some(index) = self.connection(source, target) {
            return (index, false);
        }
        let kind = self.kind(target.node);
        if !kind.accepts_multiple(target.port)
            && let Some(index) = self.incoming(target)
        {
            self.cables[index].source = source;
            return (index, true);
        }
        let index = self.cables.len();
        self.cables.push(Connection {
            source,
            target,
            amount: kind.initial_amount(target.port),
        });
        (index, true)
    }

    /// Remove incident connections and return their former indices to the caller.
    pub(crate) fn remove_module(&mut self, removed: usize) -> Vec<usize> {
        self.modules.remove(removed);
        let mut removed_cables = Vec::new();
        let mut index = 0;
        self.cables.retain_mut(|cable| {
            let current = index;
            index += 1;
            if cable.source.node == removed || cable.target.node == removed {
                removed_cables.push(current);
                return false;
            }
            for endpoint in [&mut cable.source, &mut cable.target] {
                endpoint.node -= usize::from(endpoint.node > removed);
            }
            true
        });
        removed_cables
    }
}
