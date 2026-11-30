//! Rack MIDI routing and the control assignment dialog.

use eframe::egui;

use crate::{
    application::midi::{ControlChange, ControlTarget},
    instrument::{Prepared, controls::Parameter},
    presentation::{components::button, midi_learn},
};

use super::{Rack, Session};

#[derive(Default)]
pub(super) struct Learn {
    open: bool,
    target: Option<ControlTarget>,
    armed: bool,
    learned: Option<u8>,
    connected: bool,
}

impl Rack {
    pub(in crate::presentation) fn midi_routing_menu(
        &mut self,
        ui: &mut egui::Ui,
        connected: bool,
    ) {
        let destination = &mut self.session.midi.destination;
        let label = self
            .session
            .devices
            .iter()
            .find(|device| Some(device.id) == *destination)
            .map_or("Follow selection", |device| {
                self.session.instruments[device.instrument].label()
            });
        ui.menu_button(format!("Destination · {label}"), |ui| {
            if ui
                .selectable_value(destination, None, "Follow selection")
                .clicked()
            {
                ui.close();
            }
            for device in &self.session.devices {
                let instrument = &self.session.instruments[device.instrument];
                let keyboard = matches!(
                    self.performance
                        .entry(device.id)
                        .or_default()
                        .prepared(&instrument.diagram.graph),
                    Prepared::Keyboard(_)
                );
                if keyboard
                    && ui
                        .selectable_value(
                            destination,
                            Some(device.id),
                            format!("{} · {}", instrument.label(), device.id + 1),
                        )
                        .clicked()
                {
                    ui.close();
                }
            }
        });
        let can_edit = connected || !self.session.midi.bindings.is_empty();
        if ui
            .add_enabled(can_edit, egui::Button::new("MIDI Learn…"))
            .clicked()
        {
            self.midi_learn = Learn {
                open: true,
                connected,
                ..Learn::default()
            };
            ui.close();
        }
    }

    pub(in crate::presentation) fn receive_midi(
        &mut self,
        changes: &[ControlChange],
        connected: bool,
    ) {
        self.midi_learn.connected = connected;
        if !connected {
            self.midi_learn.armed = false;
            return;
        }
        for &change in changes {
            if self.midi_learn.armed {
                self.midi_learn.armed = false;
                if let Some(target) = self.midi_learn.target.clone()
                    && self.session.control_position(&target).is_some()
                {
                    self.session.midi.bind(change.number, target);
                    self.midi_learn.learned = Some(change.number);
                    continue;
                }
            }
            self.session.apply_midi_control(change);
        }
    }

    pub(super) fn show_midi_learn(&mut self, ui: &mut egui::Ui) {
        if let Some(target) = midi_learn::take_request(ui.ctx()) {
            if self.session.control_position(&target).is_some() {
                let connected = self.midi_learn.connected;
                self.midi_learn = Learn {
                    open: true,
                    target: Some(target),
                    armed: connected,
                    connected,
                    learned: None,
                };
            } else {
                self.status = Some((
                    "Save the instrument before learning this control.".into(),
                    true,
                ));
            }
        }
        let learn = &mut self.midi_learn;
        if !learn.open {
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("rack-midi-learn")).show(ui.ctx(), |ui| {
            ui.set_min_width(380.0);
            ui.heading("MIDI Learn");
            if let Some(target) = choose_target(ui, &self.session) {
                learn.target = Some(target);
                learn.armed = false;
                learn.learned = None;
            }
            if let Some(target) = &learn.target {
                ui.label(target_label(&self.session, target));
                if learn.armed {
                    ui.label("Move a MIDI control to assign it.");
                    if ui.add(button("Cancel Learn")).clicked() {
                        learn.armed = false;
                    }
                } else {
                    if let Some(cc) = learn.learned {
                        ui.label(format!("Assigned CC {cc}"));
                    }
                    if ui
                        .add_enabled(learn.connected, button("Learn Next CC"))
                        .clicked()
                    {
                        learn.armed = true;
                        learn.learned = None;
                    }
                }
            }
            if !self.session.midi.bindings.is_empty() {
                ui.separator();
                let mut remove = None;
                egui::ScrollArea::vertical()
                    .max_height(190.0)
                    .show(ui, |ui| {
                        for binding in &self.session.midi.bindings {
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "CC {} · {}",
                                    binding.cc,
                                    target_label(&self.session, &binding.target)
                                ));
                                if ui.add(button("Remove")).clicked() {
                                    remove = Some(binding.cc);
                                }
                            });
                        }
                    });
                if let Some(cc) = remove {
                    self.session
                        .midi
                        .bindings
                        .retain(|binding| binding.cc != cc);
                    if learn.learned == Some(cc) {
                        learn.learned = None;
                    }
                }
            }
            ui.separator();
            ui.add(button("Close")).clicked()
        });
        if modal.inner || modal.should_close() {
            *learn = Learn::default();
        }
    }
}

fn choose_target(ui: &mut egui::Ui, session: &Session) -> Option<ControlTarget> {
    let mut chosen = None;
    ui.menu_button("Choose Instrument Control", |ui| {
        for device in &session.devices {
            let instrument = &session.instruments[device.instrument];
            ui.menu_button(
                format!("{} · {}", instrument.label(), device.id + 1),
                |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for node in instrument.diagram.nodes() {
                                let parameters = Parameter::choices(node.settings);
                                if parameters.is_empty() {
                                    continue;
                                }
                                ui.menu_button(node.label(), |ui| {
                                    for &parameter in parameters {
                                        if ui.button(parameter.label()).clicked() {
                                            chosen = Some(ControlTarget {
                                                device: device.id,
                                                module: node.title.into(),
                                                parameter,
                                            });
                                            ui.close();
                                        }
                                    }
                                });
                            }
                        });
                },
            );
        }
    });
    chosen
}

fn target_label(session: &Session, target: &ControlTarget) -> String {
    let device = session
        .devices
        .iter()
        .find(|device| device.id == target.device);
    let instrument = device.map_or("Removed instrument", |device| {
        session.instruments[device.instrument].label()
    });
    let module = session
        .control_position(target)
        .map_or(target.module.as_str(), |(index, node)| {
            session.instruments[index].diagram.node(node).label()
        });
    format!("{instrument} · {module} · {}", target.parameter.label())
}
