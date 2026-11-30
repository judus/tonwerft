//! The instrument editor's label and color controls.

use eframe::egui;

use super::model::{Diagram, Selection};
use crate::{
    instrument::document::Appearance,
    presentation::{components::button, theme},
};

pub(super) fn show(
    ui: &mut egui::Ui,
    diagram: &mut Diagram,
    default_name: &str,
    finish: theme::Finish,
) {
    let [red, green, blue, _] = finish.device().plate[0].to_array();
    let default_color = [red, green, blue];
    let side = ui.available_width() >= 860.0 || ui.available_height() < 320.0;
    let panel = if side {
        egui::Panel::right("appearance-inspector").exact_size(248.0)
    } else {
        egui::Panel::top("appearance-inspector-compact")
    };
    panel
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(10, 8)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if side {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    instrument(ui, diagram, default_name, default_color);
                    ui.separator();
                    module(ui, diagram, default_color);
                });
            } else {
                ui.columns(2, |columns| {
                    instrument(&mut columns[0], diagram, default_name, default_color);
                    module(&mut columns[1], diagram, default_color);
                });
            }
        });
}

fn instrument(ui: &mut egui::Ui, diagram: &mut Diagram, name: &str, default_color: [u8; 3]) {
    ui.heading("Instrument");
    fields(
        ui,
        &mut diagram.appearance,
        name,
        default_color,
        "Theme default",
    );
}

fn module(ui: &mut egui::Ui, diagram: &mut Diagram, default_color: [u8; 3]) {
    ui.heading("Module");
    let selected = match diagram.selected_nodes() {
        [index] => Some(*index),
        _ => None,
    };
    let mut module = selected;
    egui::ComboBox::from_id_salt("appearance-module")
        .width(ui.available_width())
        .wrap_mode(egui::TextWrapMode::Truncate)
        .selected_text(module.map_or("Select a module", |index| diagram.node(index).label()))
        .show_ui(ui, |ui| {
            for (index, node) in diagram.nodes().enumerate() {
                if ui
                    .selectable_value(&mut module, Some(index), node.label())
                    .on_hover_text(node.title)
                    .clicked()
                {
                    ui.close();
                }
            }
        });
    if module != selected {
        diagram.selected = module.map(Selection::node);
    }
    if let Some(index) = module {
        let inherited = diagram.appearance.color.unwrap_or(default_color);
        let node = &mut diagram.node_views[index];
        ui.push_id(index, |ui| {
            fields(
                ui,
                &mut node.appearance,
                &node.title,
                inherited,
                "Inherit instrument",
            );
        });
    }
}

fn fields(
    ui: &mut egui::Ui,
    appearance: &mut Appearance,
    default_label: &str,
    inherited_color: [u8; 3],
    reset_hint: &str,
) {
    let label = ui.label("Label");
    let mut value = appearance.label.clone().unwrap_or_default();
    if ui
        .add(
            egui::TextEdit::singleline(&mut value)
                .hint_text(default_label)
                .desired_width(ui.available_width()),
        )
        .labelled_by(label.id)
        .changed()
    {
        appearance.label = (!value.trim().is_empty()).then_some(value);
    }

    ui.horizontal(|ui| {
        ui.label("Color");
        let mut color = appearance.color.unwrap_or(inherited_color);
        if ui
            .color_edit_button_srgb(&mut color)
            .accessible_name("Color")
            .changed()
        {
            appearance.color = Some(color);
        }
        if ui
            .add_enabled(appearance.color.is_some(), button("Reset").small())
            .on_hover_text(reset_hint)
            .clicked()
        {
            appearance.color = None;
        }
    });
}
