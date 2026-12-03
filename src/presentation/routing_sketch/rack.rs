mod device_panel;
mod effects;
mod factory_patches;
#[cfg(target_os = "linux")]
mod midi;
mod mixer;
mod patch_dialog;
mod patch_file;
mod patch_library;
mod patch_strip;
mod rack_file;
mod reorder;
mod session;
mod transport;
mod wav_dialog;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use anyhow::{Result, ensure};
use eframe::egui;

use super::{
    canvas_geometry::CanvasOptions,
    editor::{Editor, ToolbarAction},
    effect_panel::ModuleMeters,
    examples, instrument_file,
    instrument_view::{self, PanelMode},
    model::Diagram,
    playback::Performance,
    rack_panel::{self, RackFrame},
    sound_lab,
};
use crate::{
    application::PlaybackRequest,
    effects::Kind as EffectKind,
    generator::Note,
    instrument::Prepared,
    playback::{
        Edge,
        rack::{
            DRAFT_DEVICE, DeviceFrame, InputFrame, NoteSource, Playheads,
            effects::{Id as EffectId, Insert, Target},
            mix::{ChannelMix, Meters},
        },
    },
    presentation::{components::button, keyboard::ComputerKeys, midi_learn, theme::Finish},
};

use super::performance_panel;
use device_panel::{Action as DeviceAction, HeaderState};
use session::{Audition, Device, Session};

pub(in crate::presentation) struct Rack {
    session: Session,
    canvas_options: CanvasOptions,
    performance: HashMap<usize, Performance>,
    audition: Option<usize>,
    keys: ComputerKeys,
    pointer: Option<Note>,
    status: Option<(String, bool)>,
    confirm_discard: bool,
    reveal_device: Option<usize>,
    collapsed_devices: HashSet<usize>,
    keyboard_collapsed: bool,
    patch_dialog: Option<patch_dialog::Dialog>,
    patch_rename: Option<patch_strip::Rename>,
    mixer: mixer::Panel,
    transport: transport::Panel,
    wav: wav_dialog::Export,
    #[cfg(target_os = "linux")]
    midi_learn: midi::Learn,
}

#[derive(Clone, Copy)]
struct RackReadouts<'a> {
    playheads: Playheads,
    meters: &'a Meters,
}

impl<'a> RackReadouts<'a> {
    fn module_meters(self, device: usize) -> ModuleMeters<'a> {
        ModuleMeters {
            device,
            snapshot: self.meters,
        }
    }
}

impl Default for Rack {
    fn default() -> Self {
        let mut session = Session::default();
        session.add_example("2-XM", examples::xm_stack());
        Self {
            session,
            canvas_options: CanvasOptions::default(),
            performance: HashMap::new(),
            audition: None,
            keys: ComputerKeys::default(),
            pointer: None,
            status: None,
            confirm_discard: false,
            reveal_device: None,
            collapsed_devices: HashSet::new(),
            keyboard_collapsed: false,
            patch_dialog: None,
            patch_rename: None,
            mixer: mixer::Panel::default(),
            transport: transport::Panel::default(),
            wav: wav_dialog::Export::default(),
            #[cfg(target_os = "linux")]
            midi_learn: midi::Learn::default(),
        }
    }
}

impl Rack {
    pub(in crate::presentation) fn editing(&self) -> bool {
        self.session.editor.is_some()
    }

    pub(in crate::presentation) fn file_menu(&mut self, ui: &mut egui::Ui) {
        if self.editing() {
            if ui.button("Save Instrument…").clicked() {
                ui.close();
                self.save();
            }
            if ui.button("Back to Rack").clicked() {
                ui.close();
                self.back();
            }
        } else {
            if ui.button("New Instrument").clicked() {
                ui.close();
                self.status = None;
                self.session.editor = Some(Editor::default());
            }
            ui.separator();
            if ui.button("Open Rack…").clicked() {
                ui.close();
                if let Some(path) = rack_dialog().set_title("Open Tonwerft Rack").pick_file() {
                    self.open_rack(&path);
                }
            }
            if ui.button("Save Rack…").clicked() {
                ui.close();
                self.save_rack(false);
            }
            if ui.button("Export Portable Rack…").clicked() {
                ui.close();
                self.save_rack(true);
            }
            if ui
                .add_enabled(!self.wav.busy(), egui::Button::new("Export Stereo WAV…"))
                .clicked()
            {
                ui.close();
                self.wav.open();
            }
        }
    }

    pub(in crate::presentation) fn open_rack(&mut self, path: &Path) {
        let result = rack_file::open(&mut self.session, path);
        if result.is_ok() {
            self.reveal_selected();
            self.collapsed_devices.clear();
            self.transport.playing = false;
            #[cfg(target_os = "linux")]
            {
                self.midi_learn = midi::Learn::default();
            }
        }
        self.report(result.map(|()| format!("Opened {}", path.display())));
    }

    fn save_rack(&mut self, portable: bool) {
        let title = if portable {
            "Export Portable Tonwerft Rack"
        } else {
            "Save Tonwerft Rack"
        };
        let name = if portable { "Portable" } else { "Untitled" };
        let Some(mut path) = rack_dialog()
            .set_title(title)
            .set_file_name(format!("{name}.{}", rack_file::EXTENSION))
            .save_file()
        else {
            return;
        };
        let result = (|| {
            if path.extension().is_none() {
                path.set_extension(rack_file::EXTENSION);
                ensure!(
                    !path.try_exists()?,
                    "{} already exists. Include the extension to replace it.",
                    path.display()
                );
            }
            ensure!(
                path.extension()
                    .is_some_and(|extension| extension == rack_file::EXTENSION),
                "Use the .{} extension to save a rack",
                rack_file::EXTENSION
            );
            if portable {
                rack_file::export_portable(&self.session, &path)?;
                Ok(format!("Exported portable rack to {}", path.display()))
            } else {
                rack_file::save(&self.session, &path)?;
                Ok(format!("Saved {}", path.display()))
            }
        })();
        self.report(result);
    }

    pub(in crate::presentation) fn rack_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Add Instrument…").clicked() {
            ui.close();
            if let Some(path) = file_dialog()
                .set_title("Add Tonwerft Instrument")
                .pick_file()
            {
                let result = self.session.add_file(&path);
                if result.is_ok() {
                    self.reveal_selected();
                }
                self.report(result.map(|name| format!("Added {name}")));
            }
        }
        let chosen = ui
            .menu_button("Saved This Session", |ui| {
                let mut chosen = None;
                let mut saved = self
                    .session
                    .instruments
                    .iter()
                    .enumerate()
                    .filter(|(_, instrument)| instrument.path.is_some())
                    .peekable();
                if saved.peek().is_none() {
                    ui.weak("Save an instrument to list it here");
                }
                for (index, instrument) in saved {
                    if ui.button(instrument.label()).clicked() {
                        chosen = Some(index);
                        ui.close();
                    }
                }
                chosen
            })
            .inner
            .flatten();
        if let Some(index) = chosen {
            self.session.add(index);
            self.reveal_selected();
            self.status = Some((
                format!("Added {}", self.session.instruments[index].label()),
                false,
            ));
        }
        ui.menu_button("Add Effect", |ui| {
            for kind in EffectKind::ALL {
                if ui.button(super::effect_panel::title(kind)).clicked() {
                    let target = self
                        .session
                        .selected_device()
                        .filter(|slot| {
                            self.performance
                                .entry(slot.id)
                                .or_default()
                                .has_audio_output(&slot.diagram.graph, slot.routes)
                        })
                        .map(|slot| Target::Channel(slot.id));
                    self.reveal_device = Some(self.session.add_effect(kind, target));
                    ui.close();
                }
            }
        });
        ui.menu_button("Examples", |ui| {
            type Example = (&'static str, fn() -> Diagram);
            if ui
                .add_enabled(
                    self.session.arrangement.tracks.len()
                        <= crate::sequencer::arrangement::TRACK_LIMIT - 3,
                    egui::Button::new("Add Transport Demo"),
                )
                .clicked()
            {
                self.session.add_transport_demo();
                self.status = Some(("Added Syncussion and bass transport tracks".into(), false));
                ui.close();
            }
            let examples: [Example; 10] = [
                ("PRO-800", examples::pro_800),
                ("Syncussion", examples::syncussion),
                ("2-XM stack", examples::xm_stack),
                ("2-XM voice", examples::xm_voice),
                ("Pulse width modulation", examples::pulse_width),
                ("Bass + Kick jam", examples::jam),
                ("Step sequencer", examples::sequencer),
                ("Sound Lab routing", sound_lab::example),
                ("Starter instrument", examples::starter),
                ("Modulation study", examples::modulation_study),
            ];
            for (label, make) in examples {
                if ui.button(label).clicked() {
                    self.session.add_example(label, make());
                    self.reveal_selected();
                    self.status = None;
                    ui.close();
                }
            }
        });
    }

    pub(in crate::presentation) fn edit_menu(&mut self, ui: &mut egui::Ui) {
        if let Some(editor) = &mut self.session.editor {
            editor.edit_menu(ui);
        }
    }

    pub(in crate::presentation) fn view_menu(&mut self, ui: &mut egui::Ui) {
        if let Some(editor) = &mut self.session.editor {
            editor.view_menu(ui, &mut self.canvas_options);
        } else {
            self.mixer.menu(ui);
        }
    }

    fn save(&mut self) {
        let Some(editor) = &self.session.editor else {
            return;
        };
        let existing = editor
            .source
            .and_then(|index| self.session.instruments[index].path.clone());
        let path = existing.or_else(|| {
            file_dialog()
                .set_title("Save Tonwerft Instrument")
                .set_file_name(format!(
                    "{}.{}",
                    self.session.default_name(editor.source),
                    instrument_file::EXTENSION
                ))
                .save_file()
                .map(|mut path| {
                    if path.extension().is_none() {
                        path.set_extension(instrument_file::EXTENSION);
                    }
                    path
                })
        });
        if let Some(path) = path {
            let result = self.session.save(&path);
            if result.is_ok() {
                self.reveal_selected();
            }
            self.report(result.map(|name| format!("Saved {name}")));
        }
    }

    fn reveal_selected(&mut self) {
        self.reveal_device = self.session.selected;
    }

    pub(in crate::presentation) fn status(&self) -> Option<(&str, bool)> {
        self.status
            .as_ref()
            .map(|(message, error)| (message.as_str(), *error))
    }

    fn report(&mut self, result: Result<String>) {
        self.status = Some(match result {
            Ok(message) => (message, false),
            Err(error) => (format!("{error:#}"), true),
        });
    }

    fn back(&mut self) {
        if let Some(editor) = &self.session.editor {
            match self.session.has_edits(editor) {
                Ok(false) => {
                    self.session.editor = None;
                    self.reveal_selected();
                }
                Ok(true) => self.confirm_discard = true,
                Err(error) => self.report(Err(error)),
            }
        }
    }

    fn discard_dialog(&mut self, ui: &egui::Ui) {
        if self.confirm_discard {
            egui::Modal::new(egui::Id::unique("discard-instrument-draft")).show(ui.ctx(), |ui| {
                ui.heading("Discard unsaved instrument changes?");
                ui.horizontal(|ui| {
                    if ui.add(button("Keep Editing")).clicked() {
                        self.confirm_discard = false;
                    }
                    if ui.add(button("Discard and Return")).clicked() {
                        self.session.editor = None;
                        self.reveal_selected();
                        self.confirm_discard = false;
                        self.status = None;
                    }
                });
            });
        }
    }

    pub(in crate::presentation) fn show(
        &mut self,
        ui: &mut egui::Ui,
        finish: Finish,
        playheads: Playheads,
        meters: &Meters,
    ) -> InputFrame {
        let candidate = self.audition_id();
        if self.audition != candidate {
            self.clear_keyboard();
        }
        let mut notes = Vec::new();
        let readouts = RackReadouts { playheads, meters };
        let rack_edges = ui.available_rect_before_wrap().x_range();
        let mut workspace = egui::Frame::central_panel(ui.style());
        workspace.inner_margin.left = 0;
        workspace.inner_margin.right = 0;
        egui::CentralPanel::default()
            .frame(workspace)
            .show(ui, |ui| {
                let keyboard_height = if self.keyboard_collapsed {
                    0.0
                } else {
                    performance_panel::DECK_HEIGHT
                };
                RackFrame::dock("rack-performance")
                    .exact_size(RackFrame::DOCK_OVERHEAD + keyboard_height)
                    .show(ui, |ui| self.keyboard(ui, finish, &mut notes));
                if self.editing() {
                    self.show_editor(ui, finish, readouts);
                } else {
                    self.mixer
                        .dock(ui, &mut self.session, &mut self.performance, finish, meters);
                    ui.shrink_clip_rect(egui::Rect::from_x_y_ranges(
                        rack_edges,
                        ui.available_rect_before_wrap().y_range(),
                    ));
                    self.show_rack(ui, finish, readouts);
                }
            });
        if let Some(result) = self.wav.poll() {
            self.report(result);
        }
        if let Some((path, range)) = self.wav.show(ui) {
            let frame = self.audio_frame();
            self.wav.launch(path, range, frame);
        }
        self.discard_dialog(ui);
        self.show_patch_dialog(ui);
        #[cfg(target_os = "linux")]
        self.show_midi_learn(ui);
        let mut frame = self.audio_frame();
        if candidate == frame.keyboard {
            frame.notes = notes;
        } else {
            self.clear_keyboard();
        }
        self.audition = frame.keyboard;
        frame
    }

    fn audition_id(&self) -> Option<usize> {
        self.session.audition().map(|audition| match audition {
            Audition::Editor => DRAFT_DEVICE,
            Audition::Device(id) => id,
        })
    }

    pub(in crate::presentation) fn stop_performance(&mut self) {
        self.transport.playing = false;
        self.performance.values_mut().for_each(Performance::stop);
        self.clear_keyboard();
    }

    fn clear_keyboard(&mut self) {
        self.keys.clear();
        self.keys.take_edges();
        self.pointer = None;
    }

    fn keyboard(&mut self, ui: &mut egui::Ui, finish: Finish, notes: &mut Vec<(NoteSource, Edge)>) {
        let target = if let Some(editor) = &mut self.session.editor {
            Some((DRAFT_DEVICE, "Instrument draft", &mut editor.diagram.graph))
        } else if let Some(device) = self
            .session
            .devices
            .iter_mut()
            .find(|device| Some(device.id) == self.session.selected && device.powered)
        {
            let label = self.session.instruments[device.instrument].label();
            Some((device.id, label, &mut device.diagram.graph))
        } else {
            None
        };
        let unavailable = if let Some((id, name, graph)) = target {
            let performance = self.performance.entry(id).or_default();
            let prepared = performance.prepared(graph);
            if matches!(prepared, Prepared::Keyboard(_)) {
                let pads = graph.keyboard.active_pads();
                let label = if pads.is_some() {
                    "Drum pads"
                } else {
                    "Keyboard"
                };
                let title = format!("{label} · {name}");
                let held = self.keys.held(ui, pads);
                let keys = RackFrame::new(finish, None).show_collapsible(
                    ui,
                    &title,
                    &mut self.keyboard_collapsed,
                    |ui| performance.show_keyboard(ui, graph, finish, held),
                );
                notes.extend(
                    self.keys
                        .take_edges()
                        .into_iter()
                        .map(|edge| (NoteSource::Keys, edge)),
                );
                let (changes, pointer) = keys.map_or_default(|keys| (keys.changes, keys.pointer));
                for next in changes.into_iter().chain([pointer]) {
                    if self.pointer != next {
                        if let Some(old) = self.pointer {
                            notes.push((NoteSource::Pointer, Edge::Off(old)));
                        }
                        if let Some(note) = next {
                            notes.push((NoteSource::Pointer, Edge::press(note)));
                        }
                        self.pointer = next;
                    }
                }
                return;
            }
            if let Prepared::Invalid(error) = prepared {
                *error
            } else {
                "Select a keyboard instrument to play alongside the sequence"
            }
        } else if self.session.devices.is_empty() {
            "Add an instrument to play it"
        } else {
            "Keyboard · selected instrument is off"
        };
        self.clear_keyboard();
        let frame = RackFrame::new(finish, None);
        let disabled_deck = |ui: &mut egui::Ui| {
            let mut graph = crate::instrument::InstrumentGraph::default();
            ui.add_enabled_ui(false, |ui| {
                performance_panel::show(
                    ui,
                    finish,
                    &mut graph.voices,
                    &mut crate::performance::Wheels::default(),
                    &mut graph.keyboard,
                    false,
                    &[],
                );
            });
        };
        frame.show_collapsible(ui, unavailable, &mut self.keyboard_collapsed, disabled_deck);
    }

    fn audio_frame(&mut self) -> InputFrame {
        let mut frame = InputFrame {
            master_level: self.session.master_level,
            return_level: self.session.return_level,
            transport: self.session.arrangement.plan(self.transport.playing),
            ..InputFrame::default()
        };
        self.performance.retain(|id, _| {
            if *id == DRAFT_DEVICE {
                self.session.editor.is_some()
            } else {
                self.session.devices.iter().any(|slot| slot.id == *id)
            }
        });
        let target = self.audition_id();
        for device in &self.session.devices {
            let performance = self.performance.entry(device.id).or_default();
            if !device.powered {
                performance.stop();
            }
            let request = device
                .powered
                .then(|| performance.request(&device.diagram))
                .flatten();
            if target == Some(device.id) && matches!(request, Some(PlaybackRequest::Live(..))) {
                frame.keyboard = Some(device.id);
            }
            if request.is_some() {
                append_instrument_effects(
                    &mut frame,
                    device.id,
                    performance.prepared(&device.diagram.graph),
                );
            }
            frame.devices.push(DeviceFrame {
                id: device.id,
                mix: device.mix,
                routes: device.routes,
                request,
            });
        }
        if let Some(editor) = &self.session.editor {
            let performance = self.performance.entry(DRAFT_DEVICE).or_default();
            let request = performance.request(&editor.diagram);
            if request.is_some() {
                append_instrument_effects(
                    &mut frame,
                    DRAFT_DEVICE,
                    performance.prepared(&editor.diagram.graph),
                );
            }
            if matches!(request, Some(PlaybackRequest::Live(..))) {
                frame.keyboard = Some(DRAFT_DEVICE);
            }
            frame.devices.push(DeviceFrame {
                id: DRAFT_DEVICE,
                mix: ChannelMix::default(),
                routes: [None; 2],
                request,
            });
        }
        frame
            .inserts
            .extend(self.session.effects.iter().filter_map(|effect| {
                Some(Insert {
                    id: EffectId::Rack(effect.id),
                    target: effect.target?,
                    powered: effect.powered,
                    settings: effect.settings,
                })
            }));
        #[cfg(target_os = "linux")]
        {
            frame.midi_target = match self.session.midi.destination {
                None => frame.keyboard,
                Some(id) => frame
                    .devices
                    .iter()
                    .any(|device| {
                        device.id == id && matches!(device.request, Some(PlaybackRequest::Live(..)))
                    })
                    .then_some(id),
            };
        }
        frame
    }

    fn show_editor(&mut self, ui: &mut egui::Ui, finish: Finish, readouts: RackReadouts<'_>) {
        let Some(editor) = &self.session.editor else {
            return;
        };
        let default_name = self.session.default_name(editor.source).to_owned();
        let action = self
            .session
            .editor
            .as_mut()
            .and_then(|editor| editor.toolbar(ui, finish, &default_name));
        match action {
            Some(ToolbarAction::Save) => self.save(),
            Some(ToolbarAction::Close) => self.back(),
            None => {}
        }
        if let Some(editor) = &mut self.session.editor {
            let device = self.session.selected.filter(|_| editor.source.is_some());
            self.performance
                .entry(DRAFT_DEVICE)
                .or_default()
                .show_sequence(
                    ui,
                    &mut editor.diagram.graph,
                    step_for(readouts.playheads.instrument, DRAFT_DEVICE),
                );
            midi_learn::instrument(ui, device, |ui| {
                editor.show(
                    ui,
                    finish,
                    &default_name,
                    self.canvas_options,
                    readouts.module_meters(DRAFT_DEVICE),
                );
            });
        }
    }

    fn rack_playback_targets(&mut self) -> Vec<(usize, String)> {
        let mut targets = Vec::new();
        for slot in &self.session.devices {
            let instrument = &self.session.instruments[slot.instrument];
            let prepared = self
                .performance
                .entry(slot.id)
                .or_default()
                .prepared(&slot.diagram.graph);
            if matches!(prepared, Prepared::Keyboard(_)) {
                targets.push((slot.id, instrument.label().to_owned()));
            }
        }
        targets
    }

    fn show_rack(&mut self, ui: &mut egui::Ui, finish: Finish, readouts: RackReadouts<'_>) {
        let targets = self.rack_playback_targets();
        self.transport.show(
            ui,
            &mut self.session,
            &targets,
            readouts.playheads.rack,
            finish,
        );
        if self.session.devices.is_empty() && self.session.effects.is_empty() {
            ui.label("The rack is empty");
            ui.menu_button("Add Device", |ui| self.rack_menu(ui));
            return;
        }
        let audio_channels: Vec<_> = self
            .session
            .devices
            .iter()
            .filter(|slot| {
                self.performance
                    .entry(slot.id)
                    .or_default()
                    .has_audio_output(&slot.diagram.graph, slot.routes)
            })
            .map(|slot| {
                (
                    slot.id,
                    self.session.instruments[slot.instrument].label().to_owned(),
                )
            })
            .collect();
        let bounds = egui::Rect::from_x_y_ranges(
            ui.clip_rect().x_range(),
            ui.available_rect_before_wrap().y_range(),
        );
        let mut rack_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("rack-viewport")
                .max_rect(bounds),
        );
        rack_ui.shrink_clip_rect(bounds);
        let reveal_device = self.reveal_device.take();
        let mut action = None;
        let dropped = egui::ScrollArea::vertical()
            .id_salt("rack-devices")
            .auto_shrink([false, false])
            .show(&mut rack_ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let headers = self.show_instruments(
                    ui,
                    finish,
                    readouts,
                    &targets,
                    reveal_device,
                    &mut action,
                );
                let dropped = reorder::show_drop_target(
                    ui,
                    &headers,
                    ui.cursor().top(),
                    finish.device().accent,
                );
                effects::show(
                    ui,
                    &mut self.session.effects,
                    &mut self.collapsed_devices,
                    &audio_channels,
                    finish,
                    reveal_device,
                    readouts.meters,
                );
                dropped
            })
            .inner;
        if let Some((id, slot)) = dropped
            && self.session.move_device(id, slot)
        {
            self.reveal_device = Some(id);
        } else if let Some((index, action)) = action {
            self.apply_device_action(index, action);
        }
    }

    fn show_instruments(
        &mut self,
        ui: &mut egui::Ui,
        finish: Finish,
        readouts: RackReadouts<'_>,
        targets: &[(usize, String)],
        reveal_device: Option<usize>,
        action: &mut Option<(usize, DeviceAction)>,
    ) -> Vec<(usize, egui::Rect)> {
        let mut headers = Vec::with_capacity(self.session.devices.len());
        for (index, device) in self.session.devices.iter_mut().enumerate() {
            let instrument = &self.session.instruments[device.instrument];
            ui.push_id(device.id, |ui| {
                let label = instrument.label().to_owned();
                let finish = instrument.diagram.appearance.finish.unwrap_or(finish);
                let frame = RackFrame::new(finish, instrument.diagram.appearance.color);
                let performance = self.performance.entry(device.id).or_default();
                let keyboard_selected = matches!(
                    performance.prepared(&device.diagram.graph),
                    Prepared::Keyboard(_)
                )
                .then_some(self.session.selected == Some(device.id));
                let patch = device.patch.clone();
                let state = HeaderState {
                    id: device.id,
                    powered: device.powered,
                    keyboard_selected,
                    patches: patch_strip::Strip {
                        patch: patch.as_ref(),
                        definition: &instrument.diagram,
                        library: &self.session.patch_library,
                        rename: &mut self.patch_rename,
                    },
                    theme: finish.device(),
                };
                let header = device_panel::show(
                    ui,
                    &label,
                    state,
                    &frame,
                    self.collapsed_devices.contains(&device.id),
                    |ui| {
                        show_device_contents(ui, performance, device, targets, finish, readouts);
                    },
                );
                headers.push((device.id, header.response.rect));
                if reveal_device == Some(device.id) {
                    header.response.scroll_to_me(Some(egui::Align::Min));
                }
                if let Some(event) = header.inner {
                    *action = Some((index, event));
                }
            });
            ui.add_space(rack_panel::GAP);
        }
        headers
    }

    fn apply_device_action(&mut self, index: usize, action: DeviceAction) {
        let device = &mut self.session.devices[index];
        match action {
            DeviceAction::TargetKeyboard => self.session.selected = Some(device.id),
            DeviceAction::Patch(action) => self.patch_action(index, action),
            DeviceAction::Power => device.powered = !device.powered,
            DeviceAction::ToggleCollapse => {
                if !self.collapsed_devices.remove(&device.id) {
                    self.collapsed_devices.insert(device.id);
                }
            }
            DeviceAction::Edit => {
                self.status = None;
                self.session.edit(index);
            }
            DeviceAction::Remove => {
                if self
                    .patch_rename
                    .as_ref()
                    .is_some_and(|draft| draft.device == device.id)
                {
                    self.patch_rename = None;
                }
                self.collapsed_devices.remove(&device.id);
                self.session.remove(index);
            }
        }
    }
}

fn append_instrument_effects(frame: &mut InputFrame, device: usize, program: &Prepared) {
    frame
        .inserts
        .extend(program.effects().iter().map(|effect| Insert {
            id: EffectId::Module {
                device,
                node: effect.node,
            },
            target: Target::Channel(device),
            settings: effect.settings,
            powered: true,
        }));
}

fn show_device_contents(
    ui: &mut egui::Ui,
    performance: &mut Performance,
    device: &mut Device,
    targets: &[(usize, String)],
    finish: Finish,
    readouts: RackReadouts<'_>,
) {
    let diagram = &mut device.diagram;
    if matches!(
        performance.prepared(&diagram.graph),
        Prepared::Sequence { .. }
    ) {
        ui.horizontal_wrapped(|ui| {
            route_picker(ui, "Bass", &mut device.routes[0], targets);
            route_picker(ui, "Kick", &mut device.routes[1], targets);
        });
        ui.add_enabled_ui(device.powered, |ui| {
            performance.show_sequence(
                ui,
                &mut diagram.graph,
                step_for(readouts.playheads.instrument, device.id),
            );
        });
    }
    midi_learn::instrument(ui, Some(device.id), |ui| {
        instrument_view::show(
            ui,
            diagram,
            finish,
            PanelMode {
                editing: false,
                meters: readouts.module_meters(device.id),
            },
        );
    });
}

fn step_for(playhead: Option<(usize, u8)>, id: usize) -> Option<u8> {
    playhead
        .filter(|(device, _)| *device == id)
        .map(|(_, step)| step)
}

fn route_picker(
    ui: &mut egui::Ui,
    lane: &str,
    route: &mut Option<usize>,
    targets: &[(usize, String)],
) {
    let label = match *route {
        Some(id) => targets
            .iter()
            .find(|(target, _)| *target == id)
            .map_or_else(
                || "Unavailable".into(),
                |(_, name)| format!("{name} · {}", id + 1),
            ),
        None => "This instrument".into(),
    };
    egui::ComboBox::from_id_salt(lane)
        .selected_text(format!("{lane} · {label}"))
        .show_ui(ui, |ui| {
            ui.selectable_value(route, None, "This instrument");
            for (id, name) in targets {
                ui.selectable_value(route, Some(*id), format!("{name} · {}", id + 1));
            }
        });
}

fn file_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Tonwerft instrument", &[instrument_file::EXTENSION])
}

fn rack_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Tonwerft rack", &[rack_file::EXTENSION])
}

#[cfg(test)]
mod patch_tests;
#[cfg(test)]
mod tests;
