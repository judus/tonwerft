use eframe::egui;
use std::{
    borrow::Cow,
    collections::{BTreeMap, btree_map::Entry},
};

use crate::{
    application::{Controller, PendingControl},
    audio::{AudioControls, AudioOutput, RackMessage},
    generator::SampleRate,
    playback::rack::{
        InputFrame, RackLayout,
        effects::{EffectLayout, Insert},
        mix::{ChannelMix, MeterTap, Meters},
    },
    presentation::Workbench,
    sequencer::arrangement::Plan as TransportPlan,
};

/// Composition root for the editor session, application control and native audio.
pub(crate) struct MadSynthApp {
    rack: RackControls,
    audio: AudioOutput,
    workbench: Workbench,
    error: Option<String>,
    #[cfg(target_os = "linux")]
    midi: crate::midi::MidiInput,
}

impl MadSynthApp {
    pub(crate) fn open(
        #[cfg(target_os = "linux")] context: &egui::Context,
    ) -> anyhow::Result<Self> {
        let (audio, controls) = AudioOutput::open()?;
        #[cfg(target_os = "linux")]
        let (midi, controls) = {
            let mut controls = controls;
            let Some(input) = controls.midi.take() else {
                unreachable!("Opening audio prepares MIDI ingress");
            };
            let context = context.clone();
            (
                crate::midi::MidiInput::start(input, move || context.request_repaint()),
                controls,
            )
        };
        Ok(Self {
            rack: RackControls::new(controls, audio.sample_rate),
            audio,
            workbench: Workbench::default(),
            error: None,
            #[cfg(target_os = "linux")]
            midi,
        })
    }

    fn stop_with_error(&mut self, error: String) {
        self.audio.stop();
        self.error = Some(error);
    }
}

impl eframe::App for MadSynthApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "linux")]
        {
            self.midi.refresh();
            let controls = self.midi.take_controls();
            self.workbench
                .apply_midi_controls(&controls, self.midi.status.selection.port.is_some());
        }

        if self.error.is_none()
            && let Some(error) = self.audio.poll_error()
        {
            self.stop_with_error(error);
        }
        let playheads = self.audio.playheads();
        let meters = Meters {
            channels: self.rack.channel_peaks(),
            master: self.audio.take_master_peaks(),
            aux: self.audio.take_return_peaks(),
        };
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(
                if playheads.instrument.is_some() || playheads.rack.is_some() {
                    30
                } else {
                    100
                },
            ));
        let status = self
            .error
            .as_deref()
            .map_or_else(|| self.audio.status(), Cow::Borrowed);
        let frame = self.workbench.show(
            ui,
            &status,
            playheads,
            &meters,
            #[cfg(target_os = "linux")]
            &self.midi.status,
        );
        if self.error.is_none()
            && let Err(error) = self.rack.submit(frame)
        {
            self.stop_with_error(error.into());
        }
        #[cfg(target_os = "linux")]
        if let Some(selection) = self.workbench.take_midi_request() {
            self.midi.select(selection);
        }
    }
}

struct DeviceControl {
    controller: Controller<PendingControl>,
    meter: MeterTap,
    mix: ChannelMix,
    routes: [Option<usize>; 2],
}

struct RackControls {
    output: AudioControls,
    rate: SampleRate,
    devices: BTreeMap<usize, DeviceControl>,
    inserts: Vec<Insert>,
    transport: TransportPlan,
    master_level: f64,
    return_level: f64,
    keyboard: Option<usize>,
    #[cfg(target_os = "linux")]
    midi_target: Option<usize>,
}

impl RackControls {
    fn new(output: AudioControls, rate: SampleRate) -> Self {
        Self {
            output,
            rate,
            devices: BTreeMap::new(),
            inserts: Vec::new(),
            transport: TransportPlan::default(),
            master_level: 1.0,
            return_level: 1.0,
            keyboard: None,
            #[cfg(target_os = "linux")]
            midi_target: None,
        }
    }

    fn channel_peaks(&self) -> BTreeMap<usize, [f64; 2]> {
        self.devices
            .iter()
            .map(|(&id, control)| (id, control.meter.take()))
            .collect()
    }

    fn submit(&mut self, mut frame: InputFrame) -> Result<(), &'static str> {
        let transport = frame.transport?;
        self.output.reclaim();
        frame.devices.sort_unstable_by_key(|device| device.id);
        let mut meters = BTreeMap::new();
        if !self
            .devices
            .keys()
            .copied()
            .eq(frame.devices.iter().map(|device| device.id))
        {
            let ids = frame.devices.iter().map(|device| device.id).collect();
            let layout = RackLayout::new(ids, self.rate, |id| self.devices.contains_key(&id));
            meters.extend(layout.meters());
            self.output.send(RackMessage::Slots(layout))?;
            self.devices.retain(|id, _| {
                frame
                    .devices
                    .binary_search_by_key(id, |device| device.id)
                    .is_ok()
            });
        }
        for device in frame.devices {
            let control = match self.devices.entry(device.id) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(DeviceControl {
                    controller: Controller::new(PendingControl::default(), self.rate)?,
                    meter: meters
                        .remove(&device.id)
                        .ok_or("New audio channel is missing its meter")?,
                    mix: ChannelMix::default(),
                    routes: [None; 2],
                }),
            };
            if let Some(request) = &device.request {
                control.controller.submit(request)?;
            } else {
                control.controller.silence()?;
            }
            if let Some(command) = control.controller.sink_mut().take() {
                self.output
                    .send(RackMessage::Configure(device.id, command))?;
            }
            let mix = device.mix;
            if control.mix != mix {
                self.output.send(RackMessage::ChannelMix(device.id, mix))?;
                control.mix = mix;
            }
            if control.routes != device.routes {
                self.output
                    .send(RackMessage::Routes(device.id, device.routes))?;
                control.routes = device.routes;
            }
        }
        self.submit_effects(frame.inserts)?;
        if transport != self.transport {
            self.output.send(RackMessage::Transport(transport))?;
            self.transport = transport;
        }
        if self.return_level.to_bits() != frame.return_level.to_bits() {
            self.output
                .send(RackMessage::ReturnLevel(frame.return_level))?;
            self.return_level = frame.return_level;
        }
        if self.master_level.to_bits() != frame.master_level.to_bits() {
            self.output
                .send(RackMessage::MasterLevel(frame.master_level))?;
            self.master_level = frame.master_level;
        }
        if self.keyboard != frame.keyboard {
            self.output.send(RackMessage::Keyboard(frame.keyboard))?;
            self.keyboard = frame.keyboard;
        }
        #[cfg(target_os = "linux")]
        if self.midi_target != frame.midi_target {
            self.output
                .send(RackMessage::MidiTarget(frame.midi_target))?;
            self.midi_target = frame.midi_target;
        }
        let at = self.output.input_frame();
        for (input, edge) in frame.notes {
            self.output.send(RackMessage::Note {
                frame: at,
                input,
                edge,
            })?;
        }
        Ok(())
    }

    fn submit_effects(&mut self, inserts: Vec<Insert>) -> Result<(), &'static str> {
        if self.inserts == inserts {
            return Ok(());
        }
        if inserts
            .iter()
            .filter(|insert| insert.target == crate::playback::rack::effects::Target::Return)
            .count()
            > 1
        {
            return Err("The shared return can host one effect");
        }
        for insert in &inserts {
            insert.settings.validate()?;
        }
        let same_layout = self.inserts.len() == inserts.len()
            && self
                .inserts
                .iter()
                .zip(&inserts)
                .all(|(&old, &next)| old.same_processor(next));
        if same_layout {
            for (&old, &next) in self.inserts.iter().zip(&inserts) {
                if old != next {
                    self.output.send(RackMessage::EffectControls(next))?;
                }
            }
        } else {
            let layout = EffectLayout::prepare(&inserts, &self.inserts, self.rate);
            self.output.send(RackMessage::Effects(layout))?;
        }
        self.inserts = inserts;
        Ok(())
    }
}
