//! Patch selection and inline naming in an instrument header.

use eframe::egui::{
    self,
    text::{CCursor, CCursorRange},
};

use crate::presentation::{
    components::{ButtonIcon, icon_button, labeled_readout},
    theme::{self, DeviceTheme},
};

use super::{
    super::{model::Diagram, rack_panel::RackFrame},
    patch_library::{Library, PatchEntry, Source},
};

const BUTTON: f32 = RackFrame::HEADER_BUTTON;
pub(super) const DEFAULTS: &str = "Instrument defaults";

pub(super) enum Action {
    Load(Source),
    OpenFile,
    Save,
    SaveAs,
    Export,
    Rename(String),
    Defaults,
}

pub(super) struct Rename {
    pub(super) device: usize,
    name: String,
    focus: bool,
}

impl Rename {
    pub(super) const fn refocus(&mut self) {
        self.focus = true;
    }
}

pub(super) struct Strip<'a> {
    pub(super) patch: Option<&'a PatchEntry>,
    pub(super) definition: &'a Diagram,
    pub(super) library: &'a Library,
    pub(super) rename: &'a mut Option<Rename>,
}

impl Strip<'_> {
    pub(super) fn show(self, ui: &mut egui::Ui, id: usize, theme: &DeviceTheme) -> Option<Action> {
        let name = self.patch.map_or(DEFAULTS, |entry| entry.name.as_str());
        let can_rename = self
            .patch
            .is_some_and(|entry| matches!(entry.source, Source::User { .. }));
        let editing = self.rename.as_ref().is_some_and(|draft| draft.device == id);
        let reset = ui
            .add_sized([BUTTON; 2], icon_button(ButtonIcon::Reset))
            .accessible_name("Reset patch to instrument defaults")
            .on_hover_text("Reset to instrument defaults")
            .clicked();
        let rename = ui
            .add_enabled(
                can_rename,
                icon_button(ButtonIcon::Pencil)
                    .min_size(egui::vec2(BUTTON, BUTTON))
                    .selected(editing),
            )
            .accessible_name("Rename user patch")
            .on_hover_text(if editing {
                "Cancel rename"
            } else {
                "Rename user patch"
            })
            .clicked();
        if reset {
            *self.rename = None;
        } else if rename {
            *self.rename = (!editing).then(|| Rename {
                device: id,
                name: name.into(),
                focus: true,
            });
        }

        let width = (ui.available_width() * 0.55).clamp(44.0, 232.0);
        if let Some(draft) = self.rename.as_mut().filter(|draft| draft.device == id) {
            let result = rename_field(ui, draft, width, theme);
            if result.cancelled {
                *self.rename = None;
            }
            return result.action;
        }

        let display = labeled_readout(ui, egui::vec2(width, BUTTON), theme, "PATCH", name)
            .on_hover_text(format!("{name}\nBrowse patches"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let cache = display.id.with("patch-list");
        if display.clicked() {
            ui.data_mut(|data| data.remove::<Result<Vec<PatchEntry>, String>>(cache));
        }
        egui::Popup::menu(&display)
            .show(|ui| {
                let entries = ui
                    .data(|data| data.get_temp::<Result<Vec<PatchEntry>, String>>(cache))
                    .unwrap_or_else(|| {
                        let entries = self
                            .library
                            .entries(self.definition)
                            .map_err(|error| format!("{error:#}"));
                        ui.data_mut(|data| data.insert_temp(cache, entries.clone()));
                        entries
                    });
                ui.set_width(240.0_f32.max(width));
                match entries {
                    Ok(entries) => browser(ui, &entries, self.patch.map(|entry| &entry.source)),
                    Err(error) => {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                        None
                    }
                }
            })
            .and_then(|popup| popup.inner)
            .or(reset.then_some(Action::Defaults))
    }
}

struct RenameResult {
    action: Option<Action>,
    cancelled: bool,
}

fn rename_field(
    ui: &mut egui::Ui,
    draft: &mut Rename,
    width: f32,
    device: &DeviceTheme,
) -> RenameResult {
    let mut output = egui::TextEdit::singleline(&mut draft.name)
        .font(egui::FontId::monospace(12.0))
        .align(egui::Align2::LEFT_CENTER)
        .text_color(theme::MODULATION.lerp_to_gamma(theme::TEXT, 0.25))
        .background_color(device.screen)
        .margin(egui::Margin::symmetric(8, 0))
        .min_size(egui::vec2(width, BUTTON))
        .desired_width(width)
        .show(ui);
    let input = output
        .response
        .response
        .accessible_name("Patch name")
        .on_hover_text("Enter to rename · Esc to cancel");
    if std::mem::take(&mut draft.focus) {
        input.request_focus();
        output.state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(draft.name.chars().count()),
        )));
        output.state.store(ui.ctx(), input.id);
    }
    let cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));
    let submitted = input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    RenameResult {
        action: submitted.then(|| Action::Rename(draft.name.trim().to_owned())),
        cancelled,
    }
}

fn browser(ui: &mut egui::Ui, entries: &[PatchEntry], current: Option<&Source>) -> Option<Action> {
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            for (heading, factory, empty) in [
                ("Factory", true, "No factory patches"),
                ("User", false, "No user patches"),
            ] {
                if !factory {
                    ui.separator();
                }
                ui.strong(heading);
                let mut group = entries
                    .iter()
                    .filter(|entry| matches!(entry.source, Source::Factory { .. }) == factory)
                    .peekable();
                if group.peek().is_none() {
                    ui.weak(empty);
                }
                for entry in group {
                    if ui
                        .selectable_label(current == Some(&entry.source), &entry.name)
                        .clicked()
                    {
                        ui.close();
                        return Some(Action::Load(entry.source.clone()));
                    }
                }
            }
            None
        })
        .inner
}
