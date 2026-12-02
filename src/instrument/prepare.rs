//! Maps authored values into the audition compiler and selects a playback program.

use super::{InstrumentGraph, ModuleSettings};
use crate::application::{
    FilterRequest, LfoRequest, OscillatorRequest, OutputRequest, PitchRequest,
    audition::{Jam, KeyboardInstrument, Module, Patch, Route, StereoEffect},
};

pub(crate) enum Prepared {
    Keyboard(Box<KeyboardInstrument>),
    Sequence {
        index: usize,
        jam: Result<Box<Jam>, &'static str>,
    },
    Invalid(&'static str),
}

impl Prepared {
    pub(crate) fn effects(&self) -> &[StereoEffect] {
        match self {
            Self::Keyboard(program) => &program.effects,
            Self::Sequence {
                jam: Ok(program), ..
            } => &program.effects,
            _ => &[],
        }
    }
}

impl InstrumentGraph {
    pub(crate) fn prepare(&self) -> Prepared {
        let patch = self.compile();
        let keyboard = patch
            .as_ref()
            .map_err(|&error| error)
            .and_then(Patch::prepare);
        match keyboard {
            Ok(program) => Prepared::Keyboard(Box::new(program)),
            Err(error) => {
                let Some(first_sequencer) = self
                    .modules
                    .iter()
                    .position(|module| matches!(module, ModuleSettings::Sequencer(_)))
                else {
                    return Prepared::Invalid(error);
                };
                let jam = patch.and_then(|patch| patch.prepare_jam()).map(Box::new);
                let index = jam.as_ref().map_or(first_sequencer, |jam| jam.sequencer);
                Prepared::Sequence { index, jam }
            }
        }
    }

    pub(crate) fn compile(&self) -> Result<Patch, &'static str> {
        let modules = self
            .modules
            .iter()
            .copied()
            .map(|settings| {
                Ok(match settings {
                    ModuleSettings::Keyboard => Module::Keyboard,
                    ModuleSettings::Sequencer(_) => Module::Sequencer,
                    ModuleSettings::PitchSweep(sweep) => Module::PitchSweep(sweep),
                    ModuleSettings::Percussion(exciter) => Module::Percussion(exciter.validate()?),
                    ModuleSettings::Mixer => Module::Mixer,
                    ModuleSettings::MonoMixer(gains) => Module::MonoMixer(gains),
                    ModuleSettings::Noise => Module::Noise,
                    ModuleSettings::NoteToPitch(tuning) => Module::NoteToPitch(tuning),
                    ModuleSettings::Oscillator(osc) => Module::Oscillator(OscillatorRequest {
                        waveform: osc.shape,
                        pitch: PitchRequest::Fixed(f64::from(osc.pitch_hz())),
                        start_phase_turns: f64::from(osc.phase),
                        level_db: osc.level_db(),
                        detune: osc.detune,
                        pulse_width: osc.pulse_width,
                        sync_enabled: osc.sync_enabled,
                        pulse_mix: osc.pulse_mix,
                        semitones: osc.transpose,
                        wheel_depths: crate::performance::Wheels::default(),
                    }),
                    ModuleSettings::RoutingSwitch(enabled) => Module::RoutingSwitch(enabled),
                    ModuleSettings::ControlMixer => Module::ControlMixer,
                    ModuleSettings::Envelope(envelope) => Module::Envelope(envelope.settings()?),
                    ModuleSettings::Lfo(lfo) => Module::Lfo(LfoRequest {
                        shape: lfo.shape,
                        shared: lfo.shared,
                        rate_hz: lfo.rate_hz(),
                        phase_turns: lfo.phase,
                        depth: lfo.depth,
                    }),
                    ModuleSettings::Filter(filter) => Module::Filter(
                        FilterRequest {
                            cutoff_hz: filter.cutoff_hz(),
                            resonance: filter.resonance,
                            response: filter.response,
                            low_high: filter.low_high,
                            wheel_depths: crate::performance::Wheels::default(),
                        },
                        filter.tracking,
                    ),
                    ModuleSettings::LevelPan { level, pan } => Module::LevelPan(OutputRequest {
                        level_db: level.mul_add(60.0, -60.0),
                        pan: pan.mul_add(2.0, -1.0),
                    }),
                    ModuleSettings::StereoEffect(settings) => Module::StereoEffect(settings),
                    ModuleSettings::Master => Module::Master,
                    _ => Module::Unsupported,
                })
            })
            .collect::<Result<_, &'static str>>()?;
        let routes = self
            .cables
            .iter()
            .map(|cable| Route {
                from: cable.source,
                to: cable.target,
                depth: cable.amount.as_ref().map(|amount| amount.value),
            })
            .collect();
        Ok(Patch { modules, routes })
    }
}
