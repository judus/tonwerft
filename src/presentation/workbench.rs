use eframe::egui::{self, RichText};
use std::path::Path;

use super::{routing_sketch::Rack, theme};
#[cfg(target_os = "linux")]
use crate::application::midi::{ControlChange, Selection, Status};
use crate::playback::rack::{InputFrame, Playheads, mix::Meters};

/// Native menu and instrument rack.
#[derive(Default)]
pub(crate) struct Workbench {
    rack: Rack,
    finish: theme::Finish,
    reconnect_audio: bool,
    #[cfg(target_os = "linux")]
    midi_request: Option<Selection>,
}

impl Workbench {
    pub(crate) fn open_rack(&mut self, path: &Path) {
        self.rack.open_rack(path);
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        status: &str,
        playheads: Playheads,
        meters: &Meters,
        #[cfg(target_os = "linux")] midi: &Status,
    ) -> InputFrame {
        self.finish.device().apply(ui);
        self.menu_bar(
            ui,
            #[cfg(target_os = "linux")]
            midi,
        );
        self.status_bar(ui, status);
        self.rack.show(ui, self.finish, playheads, meters)
    }

    pub(crate) fn take_audio_reconnect(&mut self) -> bool {
        std::mem::take(&mut self.reconnect_audio)
    }

    pub(crate) fn stop_performance(&mut self) {
        self.rack.stop_performance();
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn apply_midi_controls(&mut self, controls: &[ControlChange], connected: bool) {
        self.rack.receive_midi(controls, connected);
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn take_midi_request(&mut self) -> Option<Selection> {
        self.midi_request.take()
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui, #[cfg(target_os = "linux")] midi: &Status) {
        egui::Panel::top("application-menu")
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::symmetric(8, 2)),
            )
            .show(ui, |ui| {
                egui::MenuBar::new()
                    .style(compact_menu_style)
                    .config(egui::menu::MenuConfig::new().style(compact_menu_style))
                    .ui(ui, |ui| {
                        ui.menu_button("File", |ui| self.rack.file_menu(ui));
                        let editing = self.rack.editing();
                        if editing {
                            ui.menu_button("Edit", |ui| self.rack.edit_menu(ui));
                        } else {
                            ui.menu_button("Rack", |ui| self.rack.rack_menu(ui));
                        }
                        ui.menu_button("View", |ui| self.view_menu(ui));
                        ui.menu_button("Audio", |ui| {
                            if ui.button("Reconnect Default Output").clicked() {
                                self.reconnect_audio = true;
                                ui.close();
                            }
                        });
                        #[cfg(target_os = "linux")]
                        if let Some(selection) = ui
                            .menu_button("MIDI", |ui| midi_menu(ui, midi, &mut self.rack))
                            .inner
                            .flatten()
                        {
                            self.midi_request = Some(selection);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let location = if editing { "Instrument Editor" } else { "Rack" };
                            ui.label(RichText::new(location).small().color(theme::MUTED));
                            #[cfg(target_os = "linux")]
                            if let Some(port) = midi
                                .ports
                                .iter()
                                .find(|port| Some(port.id) == midi.selection.port)
                            {
                                ui.label(
                                    RichText::new(format!("MIDI · {}", port.name))
                                        .small()
                                        .color(theme::MUTED),
                                );
                            }
                        });
                    });
            });
    }

    fn status_bar(&self, ui: &mut egui::Ui, output: &str) {
        egui::Panel::top("application-status")
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::symmetric(8, 3)),
            )
            .show(ui, |ui| {
                ui.columns(2, |columns| {
                    if let Some((message, error)) = self.rack.status() {
                        let left = &mut columns[0];
                        let color = if error {
                            left.visuals().error_fg_color
                        } else {
                            theme::MUTED
                        };
                        left.add(
                            egui::Label::new(RichText::new(message).small().color(color))
                                .truncate(),
                        )
                        .on_hover_text(message);
                    }
                    columns[1].with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(output).small().color(theme::MUTED))
                                .truncate(),
                        )
                        .on_hover_text(output);
                    });
                });
            });
    }

    fn view_menu(&mut self, ui: &mut egui::Ui) {
        self.rack.view_menu(ui);
        ui.menu_button("Finish", |ui| {
            for finish in theme::Finish::ALL {
                if ui
                    .selectable_label(self.finish == finish, finish.label())
                    .clicked()
                {
                    self.finish = finish;
                    ui.close();
                }
            }
        });
    }
}

#[cfg(target_os = "linux")]
fn midi_menu(ui: &mut egui::Ui, status: &Status, rack: &mut Rack) -> Option<Selection> {
    let mut selection = status.selection;
    if let Some(error) = &status.error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    if ui
        .selectable_label(selection.port.is_none(), "Disconnected")
        .clicked()
    {
        selection.port = None;
        ui.close();
    }
    for port in &status.ports {
        if ui
            .selectable_label(selection.port == Some(port.id), &port.name)
            .clicked()
        {
            selection.port = Some(port.id);
            ui.close();
        }
    }
    ui.separator();
    ui.menu_button(format!("Channel {}", selection.channel + 1), |ui| {
        for channel in 0..16 {
            if ui
                .selectable_label(selection.channel == channel, (channel + 1).to_string())
                .clicked()
            {
                selection.channel = channel;
                ui.close();
            }
        }
    });
    ui.separator();
    rack.midi_routing_menu(ui, status.selection.port.is_some());
    (selection != status.selection).then_some(selection)
}

fn compact_menu_style(style: &mut egui::Style) {
    egui::menu::menu_style(style);
    style.spacing.interact_size.y = 24.0;
    style.spacing.item_spacing.y = 2.0;
    style.spacing.button_padding.y = 2.0;
}
