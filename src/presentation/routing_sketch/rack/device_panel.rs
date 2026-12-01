//! Header actions for one placed instrument.

use eframe::egui::{self, PointerButton, Sense};

use super::super::rack_panel::RackFrame;
use super::{
    patch_strip::{self, Strip},
    reorder::DeviceDrag,
};
use crate::presentation::{
    components::{ButtonIcon, icon_button},
    theme::DeviceTheme,
};

const HEADER_BUTTON: f32 = RackFrame::HEADER_BUTTON;

pub(super) enum Action {
    TargetKeyboard,
    Patch(patch_strip::Action),
    Power,
    ToggleCollapse,
    Edit,
    Remove,
}

pub(super) struct HeaderState<'a> {
    pub(super) id: usize,
    pub(super) powered: bool,
    pub(super) keyboard_selected: Option<bool>,
    pub(super) patches: Strip<'a>,
    pub(super) theme: &'a DeviceTheme,
}

pub(super) fn show(
    ui: &mut egui::Ui,
    name: &str,
    state: HeaderState<'_>,
    frame: &RackFrame,
    collapsed: bool,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::InnerResponse<Option<Action>> {
    let id = state.id;
    let (header, ()) = frame.show(
        ui,
        name,
        collapsed,
        |ui| header_controls(ui, name, state, collapsed),
        |ui| {
            if !collapsed {
                contents(ui);
            }
        },
    );
    let title = ui
        .interact(
            header.title_bounds,
            ui.scope_id().with("instrument-name"),
            Sense::click_and_drag(),
        )
        .accessible_name(format!("{name} instrument header"))
        .on_hover_text(format!(
            "{name}\nDouble-click to expand or collapse. Drag to reorder."
        ));
    DeviceDrag(id).attach(&title);
    let action = if title.double_clicked_by(PointerButton::Primary) {
        Some(Action::ToggleCollapse)
    } else {
        header.controls
    };
    egui::InnerResponse::new(action, header.response)
}

fn header_controls(
    controls: &mut egui::Ui,
    name: &str,
    state: HeaderState<'_>,
    collapsed: bool,
) -> Option<Action> {
    let mut action = settings_menu(controls, collapsed, &state.patches);

    let power_hint = if state.powered {
        "Turn instrument off"
    } else {
        "Turn instrument on"
    };
    if controls
        .add_sized(
            [HEADER_BUTTON; 2],
            icon_button(ButtonIcon::Power).selected(state.powered),
        )
        .accessible_name("Instrument power")
        .on_hover_text(power_hint)
        .clicked()
    {
        action = Some(Action::Power);
    }

    if let Some(selected) = state.keyboard_selected {
        let hint = if selected {
            format!("Keyboard target · {name}")
        } else {
            format!("Route keyboard to {name}")
        };
        if controls
            .add_sized(
                [HEADER_BUTTON; 2],
                icon_button(ButtonIcon::Keyboard).selected(selected),
            )
            .accessible_name(format!("Keyboard target for {name}"))
            .on_hover_text(hint)
            .clicked()
        {
            action = Some(Action::TargetKeyboard);
        }
    } else {
        controls.allocate_space(egui::Vec2::splat(HEADER_BUTTON));
    }

    state
        .patches
        .show(controls, state.id, state.theme)
        .map(Action::Patch)
        .or(action)
}

fn settings_menu(ui: &mut egui::Ui, collapsed: bool, strip: &Strip<'_>) -> Option<Action> {
    let button = ui
        .add_sized([HEADER_BUTTON; 2], icon_button(ButtonIcon::Settings))
        .accessible_name("Instrument settings")
        .on_hover_text("Instrument settings");
    egui::Popup::menu(&button)
        .show(|ui| {
            let writable = strip.patch.is_some_and(|entry| entry.source.can_save());
            for (label, selection, enabled) in [
                ("Open Patch File…", patch_strip::Action::OpenFile, true),
                ("Save Patch", patch_strip::Action::Save, writable),
                ("Save Patch As…", patch_strip::Action::SaveAs, true),
                ("Export Patch File…", patch_strip::Action::Export, true),
            ] {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    ui.close();
                    return Some(Action::Patch(selection));
                }
            }
            ui.separator();
            if ui.button("Edit Instrument…").clicked() {
                ui.close();
                return Some(Action::Edit);
            }
            let collapse = if collapsed {
                "Expand Instrument"
            } else {
                "Collapse Instrument"
            };
            if ui.button(collapse).clicked() {
                ui.close();
                return Some(Action::ToggleCollapse);
            }
            ui.separator();
            if ui.button("Remove from Rack").clicked() {
                ui.close();
                return Some(Action::Remove);
            }
            None
        })
        .and_then(|menu| menu.inner)
}
