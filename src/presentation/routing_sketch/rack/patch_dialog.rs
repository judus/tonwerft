//! Patch file commands and the Save As dialog.

use std::path::PathBuf;

use anyhow::{Result, ensure};
use eframe::egui;

use super::{Rack, patch_file, patch_strip::Action};
use crate::presentation::components::button;

pub(super) struct Dialog {
    device: usize,
    name: String,
    error: Option<String>,
}

enum Choice {
    Close,
    Save,
}

impl Rack {
    pub(super) fn patch_action(&mut self, index: usize, action: Action) {
        let device = &self.session.devices[index];
        let instrument = &self.session.instruments[device.instrument];
        if !matches!(action, Action::Rename(_))
            && self
                .patch_rename
                .as_ref()
                .is_some_and(|draft| draft.device == device.id)
        {
            self.patch_rename = None;
        }
        let result = match action {
            Action::Load(source) => self
                .session
                .load_patch_source(index, source)
                .map(|name| format!("Loaded patch {name}")),
            Action::SaveAs => {
                self.patch_dialog = Some(Dialog {
                    device: device.id,
                    name: String::new(),
                    error: None,
                });
                return;
            }
            Action::OpenFile => {
                let Some(path) = file_dialog().set_title("Open Tonwerft Patch").pick_file() else {
                    return;
                };
                self.session
                    .load_patch(index, &path)
                    .map(|name| format!("Loaded patch {name}"))
            }
            Action::Save => self
                .session
                .update_patch(index)
                .map(|name| format!("Saved patch {name}")),
            Action::Export => {
                let Some(path) = file_dialog()
                    .set_title("Export Tonwerft Patch")
                    .set_file_name(format!("{}.{}", instrument.name, patch_file::EXTENSION))
                    .save_file()
                else {
                    return;
                };
                export_destination(path)
                    .and_then(|path| self.session.export_patch(index, &path))
                    .map(|name| format!("Exported patch {name}"))
            }
            Action::Rename(name) => self
                .session
                .rename_patch(index, &name)
                .map(|()| {
                    self.patch_rename = None;
                    format!("Renamed patch to {name}")
                })
                .inspect_err(|_| {
                    if let Some(draft) = &mut self.patch_rename {
                        draft.refocus();
                    }
                }),
            Action::Defaults => {
                self.session.use_instrument_defaults(index);
                Ok("Loaded instrument defaults".into())
            }
        };
        self.report(result);
    }

    pub(super) fn show_patch_dialog(&mut self, ui: &egui::Ui) {
        let Some(mut dialog) = self.patch_dialog.take() else {
            return;
        };
        let Some(index) = self
            .session
            .devices
            .iter()
            .position(|device| device.id == dialog.device)
        else {
            return;
        };
        let device = &self.session.devices[index];
        let instrument = self.session.instruments[device.instrument].label();
        let modal =
            egui::Modal::new(egui::Id::unique("instrument-patch-library")).show(ui.ctx(), |ui| {
                ui.set_width(360.0);
                if let Some(error) = &dialog.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                prompt_name(ui, instrument, &mut dialog.name)
            });
        let result = match modal.inner {
            Some(Choice::Close) => return,
            Some(Choice::Save) => {
                let name = dialog.name.trim();
                self.session
                    .create_user_patch(index, name)
                    .map(|()| format!("Saved user patch {name}"))
            }
            None if modal.should_close() => return,
            None => {
                self.patch_dialog = Some(dialog);
                return;
            }
        };
        match result {
            Ok(message) => self.report(Ok(message)),
            Err(error) => {
                dialog.error = Some(format!("{error:#}"));
                self.patch_dialog = Some(dialog);
            }
        }
    }
}

fn prompt_name(ui: &mut egui::Ui, instrument: &str, name: &mut String) -> Option<Choice> {
    ui.heading(format!("Save {instrument} patch"));
    let input = ui.text_edit_singleline(name).accessible_name("Patch name");
    if !ui.memory(|memory| memory.has_focus(input.id)) && name.is_empty() {
        input.request_focus();
    }
    ui.horizontal(|ui| {
        let submitted = input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if ui
            .add_enabled(!name.trim().is_empty(), button("Save to User Library"))
            .clicked()
            || (submitted && !name.trim().is_empty())
        {
            Some(Choice::Save)
        } else {
            ui.add(button("Cancel")).clicked().then_some(Choice::Close)
        }
    })
    .inner
}

fn file_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Tonwerft patch", &[patch_file::EXTENSION])
}

fn export_destination(mut path: PathBuf) -> Result<PathBuf> {
    if path.extension().is_none() {
        path.set_extension(patch_file::EXTENSION);
        ensure!(
            !path.try_exists()?,
            "{} already exists. Include the extension to replace it.",
            path.display()
        );
    }
    Ok(path)
}
