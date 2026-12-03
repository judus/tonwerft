use eframe::egui;
use std::{
    borrow::Cow,
    collections::{BTreeMap, btree_map::Entry},
    path::Path,
};

use crate::{
    application::{Controller, PendingControl},
    audio::{AudioControls, AudioOutput, RackMessage},
    generator::SampleRate,
    playback::rack::{
        InputFrame, RackLayout,
        effects::{EffectLayout, Id as EffectId, Insert},
        mix::{ChannelMix, MeterTap, Meters},
    },
    presentation::Workbench,
    sequencer::arrangement::Plan as TransportPlan,
};

/// Composition root for the editor session, application control and native audio.
pub(crate) struct TonwerftApp {
    audio: Option<AudioSession>,
    workbench: Workbench,
    error: Option<String>,
    #[cfg(target_os = "linux")]
    midi_selection: crate::application::midi::Selection,
}

struct AudioSession {
    output: AudioOutput,
    rack: RackControls,
    #[cfg(target_os = "linux")]
    midi: crate::midi::MidiInput,
}

impl AudioSession {
    fn open(
        #[cfg(target_os = "linux")] context: &egui::Context,
        #[cfg(target_os = "linux")] restore: crate::application::midi::Selection,
    ) -> anyhow::Result<Self> {
        let (output, controls) = AudioOutput::open()?;
        #[cfg(target_os = "linux")]
        let (midi, controls) = {
            let mut controls = controls;
            let input = controls
                .midi
                .take()
                .ok_or_else(|| anyhow::anyhow!("Audio opened without MIDI ingress"))?;
            let context = context.clone();
            let mut midi = crate::midi::MidiInput::start(input, move || context.request_repaint());
            if restore != crate::application::midi::Selection::default() {
                midi.select(restore);
            }
            (midi, controls)
        };
        Ok(Self {
            rack: RackControls::new(controls, output.sample_rate),
            output,
            #[cfg(target_os = "linux")]
            midi,
        })
    }

    fn meters(&self) -> Meters {
        Meters {
            channels: self.rack.channel_peaks(),
            master: self.output.take_master_peaks(),
            aux: self.output.take_return_peaks(),
            effect_reduction: self
                .rack
                .effect_meters
                .iter()
                .map(|(&id, meter)| (id, meter.take()[0]))
                .collect(),
        }
    }
}

impl TonwerftApp {
    pub(crate) fn open(context: &egui::Context, rack_path: Option<&Path>) -> Self {
        let mut app = Self {
            audio: None,
            workbench: Workbench::default(),
            error: None,
            #[cfg(target_os = "linux")]
            midi_selection: crate::application::midi::Selection::default(),
        };
        app.reconnect(context);
        if let Some(path) = rack_path {
            app.workbench.open_rack(path);
        }
        app
    }

    fn end_audio(&mut self) {
        // Release the old device first so an exclusive output can also be reopened.
        drop(self.audio.take());
        self.workbench.stop_performance();
    }

    fn reconnect(&mut self, context: &egui::Context) {
        #[cfg(not(target_os = "linux"))]
        let _ = context;
        self.end_audio();
        match AudioSession::open(
            #[cfg(target_os = "linux")]
            context,
            #[cfg(target_os = "linux")]
            self.midi_selection,
        ) {
            Ok(session) => {
                self.audio = Some(session);
                self.error = None;
            }
            Err(error) => self.error = Some(format!("Audio unavailable · {error:#}")),
        }
    }
}

impl eframe::App for TonwerftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if let Some(error) = self
            .audio
            .as_mut()
            .and_then(|audio| audio.output.poll_error())
        {
            self.end_audio();
            self.error = Some(error);
        }

        #[cfg(target_os = "linux")]
        let midi =
            self.audio
                .as_mut()
                .map_or_else(crate::application::midi::Status::default, |audio| {
                    audio.midi.refresh();
                    let status = &audio.midi.status;
                    let controls = audio.midi.take_controls();
                    self.workbench
                        .apply_midi_controls(&controls, status.selection.port.is_some());
                    status.clone()
                });

        let playheads = self
            .audio
            .as_ref()
            .map_or_else(Default::default, |audio| audio.output.playheads());
        let meters = self
            .audio
            .as_ref()
            .map_or_else(Meters::default, AudioSession::meters);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(
                if playheads.instrument.is_some() || playheads.rack.is_some() {
                    30
                } else {
                    100
                },
            ));
        let status = self.audio.as_ref().map_or_else(
            || Cow::Borrowed(self.error.as_deref().unwrap_or("Audio unavailable")),
            |audio| audio.output.status(),
        );
        let frame = self.workbench.show(
            ui,
            &status,
            playheads,
            &meters,
            #[cfg(target_os = "linux")]
            &midi,
        );

        #[cfg(target_os = "linux")]
        if let Some(selection) = self.workbench.take_midi_request() {
            self.midi_selection = selection;
            if let Some(audio) = &mut self.audio {
                audio.midi.select(selection);
            }
        }
        if self.workbench.take_audio_reconnect() {
            self.reconnect(ui.ctx());
        } else if let Some(audio) = &mut self.audio
            && let Err(error) = audio.rack.submit(frame)
        {
            self.end_audio();
            self.error = Some(error.into());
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
    effect_meters: BTreeMap<EffectId, MeterTap<1>>,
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
            effect_meters: BTreeMap::new(),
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
            let new_meters: Vec<_> = layout.meters().collect();
            self.output.send(RackMessage::Effects(layout))?;
            self.effect_meters.retain(|id, _| {
                self.inserts
                    .iter()
                    .filter(|old| old.id == *id)
                    .any(|&old| inserts.iter().any(|&next| old.same_processor(next)))
            });
            self.effect_meters.extend(new_meters);
        }
        self.inserts = inserts;
        Ok(())
    }
}
