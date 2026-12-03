//! Half-width rack inserts and their mixer destination controls.

use std::collections::HashSet;

use eframe::egui::{self, Sense};

use super::{
    super::{
        effect_panel,
        rack_panel::{self, RackFrame},
    },
    session::RackEffect,
};
use crate::{
    effects::Kind,
    playback::rack::{
        effects::{Id, Target},
        mix::Meters,
    },
    presentation::{
        components::{ButtonIcon, ControlSurface, PanelSlots, button, icon_button, panel_material},
        theme::Finish,
    },
};

// Four readouts and their knob hit areas, plus the rack rails.
const MIN_WIDTH: f32 = 320.0 + RackFrame::RAILS_WIDTH + 2.0 * rack_panel::FACEPLATE_INSET;

pub(super) fn show(
    ui: &mut egui::Ui,
    effects: &mut Vec<RackEffect>,
    collapsed: &mut HashSet<usize>,
    targets: &[(usize, String)],
    finish: Finish,
    reveal: Option<usize>,
    meters: &Meters,
) {
    let available = ui.available_width();
    let half = (available - rack_panel::GAP) * 0.5;
    let columns = if half >= MIN_WIDTH { 2 } else { 1 };
    let width = if columns == 2 { half } else { available };
    let mut removed = None;
    let mut return_owner = effects
        .iter()
        .find_map(|effect| (effect.target == Some(Target::Return)).then_some(effect.id));
    for row in effects.chunks_mut(columns) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = rack_panel::GAP;
            for effect in row {
                ui.push_id(("rack-effect", effect.id), |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        let is_collapsed = collapsed.contains(&effect.id);
                        let powered = effect.powered;
                        let offer_return = return_owner.is_none_or(|id| id == effect.id);
                        let name = effect_panel::title(effect.settings.kind);
                        let (header, ()) = RackFrame::new(finish, None).show(
                            ui,
                            name,
                            is_collapsed,
                            |ui| header_controls(ui, powered, is_collapsed),
                            |ui| {
                                if !is_collapsed {
                                    contents(
                                        ui,
                                        effect,
                                        targets,
                                        finish,
                                        offer_return,
                                        meters.gain_reduction(Id::Rack(effect.id)),
                                    );
                                    if effect.target == Some(Target::Return) {
                                        return_owner = Some(effect.id);
                                    } else if return_owner == Some(effect.id) {
                                        return_owner = None;
                                    }
                                }
                            },
                        );
                        if reveal == Some(effect.id) {
                            header.response.scroll_to_me(Some(egui::Align::Min));
                        }
                        let title = ui
                            .interact(
                                header.title_bounds,
                                ui.scope_id().with("effect-name"),
                                Sense::click(),
                            )
                            .accessible_name(format!("{name} header"))
                            .on_hover_text("Double-click to expand or collapse");
                        if title.double_clicked() || header.controls == Some(Action::Collapse) {
                            if is_collapsed {
                                collapsed.remove(&effect.id);
                            } else {
                                collapsed.insert(effect.id);
                            }
                            ui.ctx().request_repaint();
                        }
                        match header.controls {
                            Some(Action::Power) => effect.powered = !effect.powered,
                            Some(Action::Remove) => removed = Some(effect.id),
                            _ => {}
                        }
                    });
                });
            }
        });
        ui.add_space(rack_panel::GAP);
    }
    if let Some(id) = removed {
        collapsed.remove(&id);
        effects.retain(|effect| effect.id != id);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Power,
    Collapse,
    Remove,
}

fn header_controls(ui: &mut egui::Ui, powered: bool, collapsed: bool) -> Option<Action> {
    let size = [RackFrame::HEADER_BUTTON; 2];
    let settings = ui
        .add_sized(size, icon_button(ButtonIcon::Settings))
        .accessible_name("Effect settings")
        .on_hover_text("Effect settings");
    let action = egui::Popup::menu(&settings)
        .show(|ui| {
            if ui
                .add(button(if collapsed { "Expand" } else { "Collapse" }))
                .clicked()
            {
                ui.close();
                return Some(Action::Collapse);
            }
            if ui.add(button("Remove from Rack")).clicked() {
                ui.close();
                return Some(Action::Remove);
            }
            None
        })
        .and_then(|response| response.inner);
    if ui
        .add_sized(size, icon_button(ButtonIcon::Power).selected(powered))
        .accessible_name("Effect power")
        .on_hover_text(if powered {
            "Bypass effect"
        } else {
            "Enable effect"
        })
        .clicked()
    {
        return Some(Action::Power);
    }
    action
}

fn contents(
    ui: &mut egui::Ui,
    effect: &mut RackEffect,
    targets: &[(usize, String)],
    finish: Finish,
    offer_return: bool,
    reduction: f64,
) {
    let device = finish.device();
    egui::Frame::new()
        .fill(rack_panel::instrument_tray(finish))
        .inner_margin(rack_panel::FACEPLATE_INSET)
        .show(ui, |ui| {
            let width = ui.available_width();
            let (area, painter) = ui.allocate_painter(egui::vec2(width, 42.0), Sense::hover());
            panel_material::paint(&painter, area.rect, rack_panel::face(device));
            let mut routing = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("insert-target")
                    .max_rect(area.rect.shrink2(egui::vec2(10.0, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            routing.label("Insert on");
            let active = match effect.target {
                Some(Target::Master) => "Master",
                Some(Target::Return) => "Shared Return",
                Some(Target::Channel(id)) => targets
                    .iter()
                    .find_map(|(target, name)| (*target == id).then_some(name.as_str()))
                    .unwrap_or("Unavailable channel"),
                None => "Disconnected",
            };
            egui::ComboBox::from_id_salt("channel")
                .selected_text(active)
                .show_ui(&mut routing, |ui| {
                    ui.selectable_value(&mut effect.target, None, "Disconnected");
                    for (id, name) in targets {
                        ui.selectable_value(&mut effect.target, Some(Target::Channel(*id)), name);
                    }
                    ui.add_enabled_ui(offer_return, |ui| {
                        ui.selectable_value(
                            &mut effect.target,
                            Some(Target::Return),
                            "Shared Return",
                        );
                    });
                    ui.selectable_value(&mut effect.target, Some(Target::Master), "Master");
                });
            if effect.settings.kind == Kind::Compressor {
                let (meter, painter) = ui.allocate_painter(egui::vec2(width, 42.0), Sense::hover());
                panel_material::paint(&painter, meter.rect, rack_panel::face(device));
                effect_panel::meter(ui, &painter, meter.rect, device, 1.0, reduction);
            }
            let (knobs, painter) = ui.allocate_painter(egui::vec2(width, 106.0), Sense::hover());
            panel_material::paint(&painter, knobs.rect, rack_panel::face(device));
            let slots = PanelSlots::knob_row(knobs.rect);
            let surface = ControlSurface {
                painter: &painter,
                slots,
                device,
            };
            let wet_label = if effect.target == Some(Target::Return) {
                "WET LEVEL"
            } else {
                "MIX"
            };
            effect_panel::show(ui, &surface, &mut effect.settings, wet_label);
        });
}
