//! Header actions for one placed instrument.

use eframe::egui::{self, PointerButton, Sense};

use super::super::rack_panel::RackFrame;
use super::{Device, reorder::DeviceDrag};
use crate::presentation::components::{ButtonIcon, icon_button};

const HEADER_BUTTON: f32 = RackFrame::HEADER_BUTTON;

#[derive(Clone, Copy)]
pub(super) enum Action {
    TargetKeyboard,
    Power,
    ToggleCollapse,
    Edit,
    Remove,
}

pub(super) fn show(
    ui: &mut egui::Ui,
    name: &str,
    device: Device,
    frame: &RackFrame,
    keyboard_selected: Option<bool>,
    collapsed: bool,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::InnerResponse<Option<Action>> {
    let (header, ()) = frame.show(
        ui,
        name,
        collapsed,
        |ui| header_controls(ui, name, device, collapsed, keyboard_selected),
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
    DeviceDrag(device.id).attach(&title);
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
    device: Device,
    collapsed: bool,
    keyboard_selected: Option<bool>,
) -> Option<Action> {
    let mut action = settings_menu(controls, collapsed);

    let power_hint = if device.powered {
        "Turn instrument off"
    } else {
        "Turn instrument on"
    };
    if controls
        .add_sized(
            [HEADER_BUTTON; 2],
            icon_button(ButtonIcon::Power).selected(device.powered),
        )
        .accessible_name("Instrument power")
        .on_hover_text(power_hint)
        .clicked()
    {
        action = Some(Action::Power);
    }

    if let Some(selected) = keyboard_selected {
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
    }

    action
}

fn settings_menu(ui: &mut egui::Ui, collapsed: bool) -> Option<Action> {
    let button = ui
        .add_sized([HEADER_BUTTON; 2], icon_button(ButtonIcon::Settings))
        .accessible_name("Instrument settings")
        .on_hover_text("Instrument settings");
    egui::Popup::menu(&button)
        .show(|ui| {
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
