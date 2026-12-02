//! Ordered audio and modulation stages shared by the instrument compiler and DSP.

use crate::{envelope::EnvelopeSettings, filter::KeyTracking, lfo, performance::Wheels};

pub(crate) const MAX_STAGES: usize = 32;
pub(crate) const MONO_INPUTS: usize = 3;
pub(crate) const SWITCH_OUTPUTS: usize = 3;
pub(crate) const STAGE_LIMIT_ERROR: &str =
    "An instrument can render at most 32 connected audio or modulation stages";

pub(crate) const MAX_MODULATIONS: usize = 4;

type ModulationValues = [[f64; SWITCH_OUTPUTS]; MAX_STAGES];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ModulationSource {
    stage: u8,
    output: u8,
    pub(crate) audio_rate: bool,
}

impl ModulationSource {
    pub(crate) fn new(stage: usize, output: usize, audio_rate: bool) -> Result<Self, &'static str> {
        Ok(Self {
            stage: u8::try_from(stage).map_err(|_| STAGE_LIMIT_ERROR)?,
            output: u8::try_from(output).map_err(|_| "Modulation output is out of range.")?,
            audio_rate,
        })
    }

    fn sample(self, values: &ModulationValues) -> f64 {
        values[usize::from(self.stage)][usize::from(self.output)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SwitchInput {
    Signal(ModulationSource),
    Bend,
    ModWheel,
}

impl SwitchInput {
    pub(crate) fn audio_rate(self) -> bool {
        matches!(self, Self::Signal(source) if source.audio_rate)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Modulation {
    source: ModulationSource,
    amount: f32,
}

impl Modulation {
    pub(crate) fn new(source: ModulationSource, amount: f32) -> Self {
        Self { source, amount }
    }

    fn offset(self, values: &ModulationValues, scale: f64) -> f64 {
        self.source.sample(values) * (f64::from(self.amount) * scale)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ModulationMix<const N: usize = MAX_MODULATIONS> {
    inputs: [Modulation; N],
    len: u8,
}

impl<const N: usize> Default for ModulationMix<N> {
    fn default() -> Self {
        Self {
            inputs: [Modulation::default(); N],
            len: 0,
        }
    }
}

impl<const N: usize> ModulationMix<N> {
    pub(crate) fn push(&mut self, cable: Modulation) -> Result<(), &'static str> {
        let slot = self
            .inputs
            .get_mut(usize::from(self.len))
            .ok_or("Too many modulation sources for this input.")?;
        *slot = cable;
        self.len += 1;
        Ok(())
    }

    #[cfg(all(test, feature = "desktop"))]
    pub(crate) fn first_source(self) -> Option<usize> {
        (self.len != 0).then(|| usize::from(self.inputs[0].source.stage))
    }

    pub(crate) fn offset(&self, values: &ModulationValues, scale: f64) -> f64 {
        self.inputs[..usize::from(self.len)]
            .iter()
            .map(|cable| cable.offset(values, scale))
            .sum()
    }

    pub(crate) fn has_audio_rate(&self) -> bool {
        self.inputs[..usize::from(self.len)]
            .iter()
            .any(|cable| cable.source.audio_rate)
    }

    pub(crate) fn cutoff_offsets(&self, values: &ModulationValues) -> (Option<f64>, Option<f64>) {
        let (mut control, mut audio) = (None, None);
        for cable in &self.inputs[..usize::from(self.len)] {
            if cable.source.audio_rate && cable.amount == 0.0 {
                continue;
            }
            let sum = if cable.source.audio_rate {
                &mut audio
            } else {
                &mut control
            };
            *sum = Some(sum.unwrap_or(0.0) + cable.offset(values, 1.0));
        }
        (control, audio)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Stage<O, F> {
    Lfo {
        settings: lfo::Settings,
        depth: ModulationMix<1>,
        wheels: Wheels,
    },
    Envelope(EnvelopeSettings),
    ControlMix {
        inputs: ModulationMix,
        wheels: Wheels,
    },
    RoutingSwitch {
        input: SwitchInput,
        enabled: [bool; SWITCH_OUTPUTS],
    },
    Noise,
    Percussion {
        settings: crate::percussion::Settings,
        modulation: ModulationMix,
        wheels: Wheels,
    },
    Oscillator {
        settings: O,
        pitch_modulation: ModulationMix,
        width_modulation: ModulationMix<1>,
        sync_source: Option<u8>,
    },
    Filter {
        input: usize,
        settings: F,
        cutoff_modulation: ModulationMix,
        tracking: KeyTracking,
    },
    Gain {
        input: usize,
        modulation: ModulationMix,
        wheels: Wheels,
    },
    Sum {
        inputs: [Option<usize>; MONO_INPUTS],
        gains: [f64; MONO_INPUTS],
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Node<O, F> {
    pub(crate) id: usize,
    pub(crate) stage: Stage<O, F>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plan<O, F> {
    nodes: [Option<Node<O, F>>; MAX_STAGES],
    length: usize,
}

impl<O: Copy, F: Copy> Plan<O, F> {
    pub(crate) const fn empty() -> Self {
        Self {
            nodes: [None; MAX_STAGES],
            length: 0,
        }
    }

    pub(crate) fn oscillator(oscillator: O) -> Self {
        let mut plan = Self::empty();
        plan.nodes[0] = Some(Node {
            id: 0,
            stage: Stage::Oscillator {
                settings: oscillator,
                pitch_modulation: ModulationMix::default(),
                width_modulation: ModulationMix::default(),
                sync_source: None,
            },
        });
        plan.length = 1;
        plan
    }

    pub(crate) fn push(&mut self, id: usize, stage: Stage<O, F>) -> Result<usize, &'static str> {
        let index = self.length;
        let slot = self.nodes.get_mut(index).ok_or(STAGE_LIMIT_ERROR)?;
        *slot = Some(Node { id, stage });
        self.length += 1;
        Ok(index)
    }

    pub(crate) const fn len(&self) -> usize {
        self.length
    }

    pub(crate) fn nodes(&self) -> impl Iterator<Item = &Node<O, F>> {
        self.nodes[..self.length].iter().flatten()
    }

    pub(crate) fn stage_mut(&mut self, id: usize) -> Option<&mut Stage<O, F>> {
        self.nodes[..self.length]
            .iter_mut()
            .flatten()
            .find(|node| node.id == id)
            .map(|node| &mut node.stage)
    }

    pub(crate) fn try_map<A: Copy, B: Copy>(
        &self,
        mut oscillator: impl FnMut(O) -> Result<A, &'static str>,
        mut filter: impl FnMut(F) -> Result<B, &'static str>,
    ) -> Result<Plan<A, B>, &'static str> {
        let mut mapped = Plan::empty();
        for node in self.nodes() {
            let stage = match node.stage {
                Stage::Lfo {
                    settings,
                    depth,
                    wheels,
                } => Stage::Lfo {
                    settings,
                    depth,
                    wheels,
                },
                Stage::Envelope(settings) => Stage::Envelope(settings),
                Stage::Noise => Stage::Noise,
                Stage::Percussion {
                    settings,
                    modulation,
                    wheels,
                } => Stage::Percussion {
                    settings,
                    modulation,
                    wheels,
                },
                Stage::ControlMix { inputs, wheels } => Stage::ControlMix { inputs, wheels },
                Stage::RoutingSwitch { input, enabled } => Stage::RoutingSwitch { input, enabled },
                Stage::Oscillator {
                    settings,
                    pitch_modulation,
                    width_modulation,
                    sync_source,
                } => Stage::Oscillator {
                    settings: oscillator(settings)?,
                    pitch_modulation,
                    width_modulation,
                    sync_source,
                },
                Stage::Filter {
                    input,
                    settings,
                    cutoff_modulation,
                    tracking,
                } => Stage::Filter {
                    input,
                    settings: filter(settings)?,
                    cutoff_modulation,
                    tracking,
                },
                Stage::Gain {
                    input,
                    modulation,
                    wheels,
                } => Stage::Gain {
                    input,
                    modulation,
                    wheels,
                },
                Stage::Sum { inputs, gains } => Stage::Sum { inputs, gains },
            };
            mapped.push(node.id, stage)?;
        }
        Ok(mapped)
    }

    pub(crate) fn map_settings(
        mut self,
        mut oscillator: impl FnMut(O) -> O,
        mut filter: impl FnMut(F) -> F,
    ) -> Self {
        for node in self.nodes[..self.length].iter_mut().flatten() {
            match &mut node.stage {
                Stage::Oscillator { settings, .. } => *settings = oscillator(*settings),
                Stage::Filter { settings, .. } => *settings = filter(*settings),
                _ => {}
            }
        }
        self
    }

    pub(crate) fn same_topology(&self, other: &Self) -> bool {
        self.length == other.length
            && self.nodes().zip(other.nodes()).all(|(a, b)| {
                a.id == b.id
                    && match (a.stage, b.stage) {
                        (Stage::Oscillator { .. }, Stage::Oscillator { .. })
                        | (Stage::Lfo { .. }, Stage::Lfo { .. })
                        | (Stage::Envelope(_), Stage::Envelope(_))
                        | (Stage::ControlMix { .. }, Stage::ControlMix { .. })
                        | (Stage::RoutingSwitch { .. }, Stage::RoutingSwitch { .. })
                        | (Stage::Gain { .. }, Stage::Gain { .. })
                        | (Stage::Percussion { .. }, Stage::Percussion { .. })
                        | (Stage::Noise, Stage::Noise) => true,
                        (Stage::Filter { input: x, .. }, Stage::Filter { input: y, .. }) => x == y,
                        (Stage::Sum { inputs: x, .. }, Stage::Sum { inputs: y, .. }) => x == y,
                        _ => false,
                    }
            })
    }
}

pub(crate) use runtime::{GraphPlayer, OscillatorControl, Pitch};
pub(crate) use shared_lfo::{LfoFrame, SharedLfos};
mod runtime;
mod shared_lfo;
