//! Sample processing for the prepared instrument plan.

use super::{MAX_STAGES, MONO_INPUTS, ModulationValues, Plan, SWITCH_OUTPUTS, Stage, SwitchInput};
use crate::{
    envelope::Envelope,
    filter::{Filter, Settings as FilterSettings},
    generator::{Level, Note, SampleRate},
    lfo::Lfo,
    noise::Noise,
    oscillator::{Oscillator, OscillatorSettings, PulseWidth, semitone_ratio},
    percussion::Exciter,
    performance::Wheels,
    pitch_sweep::Sweep,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pitch {
    Note { ratio: f64, glide_ms: f32 },
    Fixed(f64),
    Sweep(Sweep),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OscillatorControl {
    pub(crate) settings: OscillatorSettings,
    pub(crate) level: Level,
    pub(crate) phase: f64,
    pub(crate) pitch: Pitch,
    pub(crate) wheel_depths: Wheels,
    pub(crate) pulse_width: PulseWidth,
    pub(crate) sync_enabled: bool,
}

impl Default for OscillatorControl {
    fn default() -> Self {
        Self {
            settings: OscillatorSettings::default(),
            level: Level::default(),
            phase: 0.0,
            wheel_depths: Wheels::default(),
            pitch: Pitch::Note {
                ratio: 1.0,
                glide_ms: 0.0,
            },
            pulse_width: PulseWidth::default(),
            sync_enabled: true,
        }
    }
}

impl OscillatorControl {
    pub(crate) fn with_wheels(mut self, wheels: Wheels, rate: SampleRate) -> Self {
        let ratio = semitone_ratio(wheels.offset(self.wheel_depths));
        self.pitch = match self.pitch {
            Pitch::Note {
                ratio: base,
                glide_ms,
            } => Pitch::Note {
                ratio: base * ratio,
                glide_ms,
            },
            Pitch::Fixed(hz) => Pitch::Fixed((hz * ratio).clamp(1.0, 0.45 * f64::from(rate.hz()))),
            Pitch::Sweep(sweep) => Pitch::Sweep(sweep),
        };
        self
    }

    pub(crate) fn with_voice_tuning(mut self, tuning: f64) -> Self {
        if let Pitch::Note { ratio, glide_ms } = self.pitch {
            self.pitch = Pitch::Note {
                ratio: ratio * tuning,
                glide_ms,
            };
        }
        self
    }

    pub(crate) fn frequency(self, note: Note) -> f64 {
        match self.pitch {
            Pitch::Note { ratio, .. } => self.settings.frequency(note.frequency() * ratio),
            Pitch::Fixed(hz) => self.settings.frequency(hz),
            Pitch::Sweep(sweep) => sweep.frequency(),
        }
    }
}

struct OscillatorVoice {
    oscillator: Oscillator,
    control: OscillatorControl,
    sweep: Option<Sweep>,
    width: f64,
    gain: f64,
    target_gain: f64,
}

impl OscillatorVoice {
    fn new(rate: SampleRate, control: OscillatorControl) -> Self {
        let gain = control.level.amplitude();
        Self {
            oscillator: Oscillator::new(rate.hz()),
            control,
            sweep: None,
            width: control.pulse_width.modulated(0.0),
            gain,
            target_gain: gain,
        }
    }

    fn apply(
        &mut self,
        control: OscillatorControl,
        note: Option<Note>,
        previous_note: Option<Note>,
        idle: bool,
    ) {
        if let Some(note) = note {
            if previous_note.is_none() {
                self.sweep = match control.pitch {
                    Pitch::Sweep(sweep) => Some(sweep),
                    _ => None,
                };
            }
            if Some(note) != previous_note
                || control.pitch != self.control.pitch
                || control.settings != self.control.settings
            {
                let frequency = self
                    .sweep
                    .map_or_else(|| control.frequency(note), Sweep::frequency);
                if idle {
                    self.oscillator.start(
                        frequency,
                        control.settings.waveform,
                        control.phase,
                        control.settings.pulse_mix,
                    );
                } else {
                    let glide_ms = match control.pitch {
                        Pitch::Note { glide_ms, .. }
                            if previous_note.is_some_and(|last| last != note) =>
                        {
                            glide_ms
                        }
                        _ => 0.0,
                    };
                    self.oscillator.retune(
                        frequency,
                        control.settings.waveform,
                        control.settings.pulse_mix,
                        glide_ms,
                    );
                }
            }
        }
        self.control = control;
        self.target_gain = control.level.amplitude();
    }

    fn next_sample(
        &mut self,
        smoothing: f64,
        width_offset: f64,
        pitch_ratio: f64,
        sync: Option<f64>,
    ) -> (f64, f64, Option<f64>) {
        let width = self.control.pulse_width.modulated(width_offset);
        self.width += (width - self.width).clamp(-smoothing, smoothing);
        self.oscillator.set_pulse_width(self.width);

        self.gain += (self.target_gain - self.gain).clamp(-smoothing, smoothing);
        if let Some(sweep) = &mut self.sweep {
            self.oscillator.sweep_to(sweep.frequency());
            sweep.advance();
        }
        let (sample, cycle) = self
            .oscillator
            .render(sync.filter(|_| self.control.sync_enabled), pitch_ratio);
        (sample * self.gain, sample, cycle)
    }
}

#[derive(Default)]
enum Processor {
    #[default]
    Unused,
    Lfo(Lfo),
    Envelope(Envelope),
    Noise(Noise),
    Percussion(Exciter),
    ControlMix,
    RoutingSwitch([f64; SWITCH_OUTPUTS]),
    Oscillator(OscillatorVoice),
    Filter(Filter),
    Gain,
    Sum([f64; MONO_INPUTS]),
}

pub(crate) struct GraphPlayer {
    rate: SampleRate,
    plan: Plan<OscillatorControl, FilterSettings>,
    processors: [Processor; MAX_STAGES],
    values: [f64; MAX_STAGES],
    modulation_values: ModulationValues,
    wheels: Wheels,
    tracking_note: Option<Note>,
    cycles: [Option<f64>; MAX_STAGES],
    frame_seconds: f64,
    smoothing: f64,
}

impl GraphPlayer {
    pub(crate) fn new(rate: SampleRate) -> Self {
        Self {
            rate,
            plan: Plan::empty(),
            processors: std::array::from_fn(|_| Processor::Unused),
            values: [0.0; MAX_STAGES],
            modulation_values: [[0.0; SWITCH_OUTPUTS]; MAX_STAGES],
            wheels: Wheels::default(),
            tracking_note: None,
            cycles: [None; MAX_STAGES],
            frame_seconds: f64::from(rate.hz()).recip(),
            smoothing: 1.0 / (0.005 * f64::from(rate.hz())),
        }
    }

    pub(crate) fn set_topology(&mut self, plan: &Plan<OscillatorControl, FilterSettings>) -> bool {
        if self.plan.same_topology(plan) {
            return false;
        }
        self.processors = std::array::from_fn(|_| Processor::Unused);
        self.values.fill(0.0);
        self.modulation_values.fill([0.0; SWITCH_OUTPUTS]);
        self.cycles.fill(None);
        self.tracking_note = None;
        for (index, (node, processor)) in plan.nodes().zip(&mut self.processors).enumerate() {
            *processor = match node.stage {
                Stage::Lfo { .. } => Processor::Lfo(Lfo::new(index)),
                Stage::ControlMix { .. } => Processor::ControlMix,
                Stage::RoutingSwitch { enabled, .. } => {
                    Processor::RoutingSwitch(enabled.map(switch_gain))
                }
                Stage::Envelope(settings) => {
                    let mut envelope = Envelope::new(self.rate.hz());
                    envelope.configure(settings);
                    Processor::Envelope(envelope)
                }
                Stage::Oscillator { settings, .. } => {
                    Processor::Oscillator(OscillatorVoice::new(self.rate, settings))
                }
                Stage::Filter { settings, .. } => Processor::Filter(Filter::new(settings)),
                Stage::Noise => Processor::Noise(Noise::new(index)),
                Stage::Percussion { settings, .. } => {
                    Processor::Percussion(Exciter::new(settings, self.rate.hz(), index))
                }
                Stage::Gain { .. } => Processor::Gain,
                Stage::Sum { gains, .. } => Processor::Sum(gains),
            };
        }
        self.plan = *plan;
        true
    }

    pub(crate) fn apply(
        &mut self,
        plan: &Plan<OscillatorControl, FilterSettings>,
        note: Option<Note>,
        previous_note: Option<Note>,
        idle: bool,
        wheels: Wheels,
    ) {
        self.wheels = wheels;
        self.tracking_note = note.or(self.tracking_note);
        for (node, processor) in plan.nodes().zip(&mut self.processors) {
            match (node.stage, processor) {
                (Stage::Envelope(settings), Processor::Envelope(envelope)) => {
                    envelope.configure(settings);
                }
                (Stage::Oscillator { settings, .. }, Processor::Oscillator(voice)) => {
                    voice.apply(settings, note, previous_note, idle);
                }
                (
                    Stage::Filter {
                        mut settings,
                        cutoff_modulation,
                        tracking,
                        ..
                    },
                    Processor::Filter(filter),
                ) => {
                    if let Some(note) = self.tracking_note {
                        settings = settings.with_tracking(tracking, note);
                    }
                    let (offset, _) = cutoff_modulation.cutoff_offsets(&self.modulation_values);
                    filter.configure(settings, offset.unwrap_or(0.0), idle);
                }
                (Stage::Percussion { settings, .. }, Processor::Percussion(source)) => {
                    source.configure(settings);
                }
                (Stage::RoutingSwitch { enabled, .. }, Processor::RoutingSwitch(gains)) => {
                    if idle {
                        *gains = enabled.map(switch_gain);
                    }
                }
                (Stage::Lfo { .. }, Processor::Lfo(_))
                | (Stage::ControlMix { .. }, Processor::ControlMix)
                | (Stage::Gain { .. }, Processor::Gain)
                | (Stage::Noise, Processor::Noise(_))
                | (Stage::Sum { .. }, Processor::Sum(_)) => {}
                _ => unreachable!("Prepared stage kind must match its processor"),
            }
        }
        self.plan = *plan;
    }

    pub(crate) fn set_gate(&mut self, open: bool, strength: f64, from_silence: bool) {
        for processor in &mut self.processors[..self.plan.len()] {
            match processor {
                Processor::Envelope(envelope) => envelope.set_gate(open),
                Processor::Percussion(source) if open => source.trigger(strength, from_silence),
                _ => {}
            }
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "A single match keeps the audio and modulation outputs for each stage explicit."
    )]
    pub(crate) fn next_sample(&mut self, shared: Option<&dyn super::LfoFrame>) -> f64 {
        for (index, (node, processor)) in self.plan.nodes().zip(&mut self.processors).enumerate() {
            let value = match (node.stage, processor) {
                (
                    Stage::Lfo {
                        settings,
                        depth,
                        wheels,
                    },
                    Processor::Lfo(lfo),
                ) => {
                    // Layers removed from the graph can finish an existing release tail.
                    let sample = shared
                        .filter(|_| settings.shared)
                        .and_then(|clocks| clocks.sample(node.id))
                        .unwrap_or_else(|| lfo.next_sample(settings, self.frame_seconds));
                    let offset =
                        depth.offset(&self.modulation_values, 1.0) + self.wheels.offset(wheels);
                    self.modulation_values[index][0] = sample[0] * settings.gain(offset);
                    self.modulation_values[index][1] = sample[1];
                    continue;
                }
                (Stage::Envelope(_), Processor::Envelope(envelope)) => envelope.next_sample(),
                (Stage::RoutingSwitch { input, enabled }, Processor::RoutingSwitch(gains)) => {
                    let incoming = match input {
                        SwitchInput::Signal(source) => source.sample(&self.modulation_values),
                        SwitchInput::Bend => f64::from(self.wheels.bend),
                        SwitchInput::ModWheel => f64::from(self.wheels.modulation),
                    };
                    render_switch(
                        incoming,
                        enabled,
                        gains,
                        &mut self.modulation_values[index],
                        self.smoothing,
                    );
                    continue;
                }
                (Stage::ControlMix { inputs, wheels }, Processor::ControlMix) => {
                    inputs.offset(&self.modulation_values, 1.0) + self.wheels.offset(wheels)
                }
                (Stage::Noise, Processor::Noise(noise)) => noise.next_sample(),
                (
                    Stage::Percussion {
                        settings,
                        modulation,
                        wheels,
                    },
                    Processor::Percussion(source),
                ) => {
                    let offset = modulation.offset(&self.modulation_values, 1.0)
                        + self.wheels.offset(wheels);
                    self.modulation_values[index][1] = f64::from(settings.tune).mul_add(2.0, -1.0);
                    source.next_sample(offset)
                }
                (
                    Stage::Gain {
                        input,
                        modulation,
                        wheels,
                    },
                    Processor::Gain,
                ) => {
                    let offset = modulation.offset(&self.modulation_values, 1.0)
                        + self.wheels.offset(wheels);
                    self.values[input] * (1.0 + offset).max(0.0)
                }
                (
                    Stage::Oscillator {
                        pitch_modulation,
                        width_modulation,
                        sync_source,
                        ..
                    },
                    Processor::Oscillator(voice),
                ) => {
                    let offset = width_modulation.offset(&self.modulation_values, 0.01);
                    let sync = sync_source.and_then(|source| self.cycles[usize::from(source)]);
                    let pitch_ratio =
                        semitone_ratio(pitch_modulation.offset(&self.modulation_values, 1.0));
                    let (audio, wave, cycle) =
                        voice.next_sample(self.smoothing, offset, pitch_ratio, sync);
                    self.cycles[index] = cycle;
                    self.values[index] = audio;
                    self.modulation_values[index][0] = wave;
                    continue;
                }
                (
                    Stage::Filter {
                        input,
                        cutoff_modulation,
                        ..
                    },
                    Processor::Filter(filter),
                ) => {
                    let (control, audio) =
                        cutoff_modulation.cutoff_offsets(&self.modulation_values);
                    filter.process(self.values[input], self.smoothing, control, audio)
                }
                (
                    Stage::Sum {
                        inputs,
                        gains: targets,
                    },
                    Processor::Sum(gains),
                ) => mix_audio(inputs, gains, targets, &self.values, self.smoothing),
                _ => unreachable!("Prepared stage kind must match its processor"),
            };
            self.values[index] = value;
            self.modulation_values[index][0] = value;
        }
        self.plan
            .len()
            .checked_sub(1)
            .map_or(0.0, |index| self.values[index])
    }
}

fn render_switch(
    input: f64,
    enabled: [bool; SWITCH_OUTPUTS],
    gains: &mut [f64; SWITCH_OUTPUTS],
    output: &mut [f64; SWITCH_OUTPUTS],
    smoothing: f64,
) {
    for ((value, gain), open) in output.iter_mut().zip(gains).zip(enabled) {
        *gain += (switch_gain(open) - *gain).clamp(-smoothing, smoothing);
        *value = input * *gain;
    }
}

fn mix_audio(
    inputs: [Option<usize>; MONO_INPUTS],
    gains: &mut [f64; MONO_INPUTS],
    targets: [f64; MONO_INPUTS],
    values: &[f64; MAX_STAGES],
    smoothing: f64,
) -> f64 {
    let mut output = 0.0;
    for ((input, gain), target) in inputs.into_iter().zip(gains).zip(targets) {
        *gain += (target - *gain).clamp(-smoothing, smoothing);
        if let Some(input) = input {
            output += values[input] * *gain;
        }
    }
    output
}

fn switch_gain(open: bool) -> f64 {
    f64::from(u8::from(open))
}
