//! Instrument appearance and properties of the selected module or cable.

use eframe::egui::{self, RichText};

use super::model::{Diagram, Selection, SocketId};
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
    let finish = diagram.appearance.finish.unwrap_or(finish);
    let [red, green, blue, _] = finish.device().plate[0].to_array();
    let default_color = [red, green, blue];
    let side = ui.available_width() >= 860.0 || ui.available_height() < 320.0;
    let panel = if side {
        egui::Panel::right("instrument-inspector").exact_size(248.0)
    } else {
        egui::Panel::top("instrument-inspector-compact").exact_size(164.0)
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
                    selection(ui, diagram, default_color);
                });
            } else {
                ui.columns(2, |columns| {
                    instrument(&mut columns[0], diagram, default_name, default_color);
                    selection(&mut columns[1], diagram, default_color);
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

fn selection(ui: &mut egui::Ui, diagram: &mut Diagram, default_color: [u8; 3]) {
    if let Some(Selection::Cable(index)) = diagram.selected {
        cable(ui, diagram, index);
    } else {
        module(ui, diagram, default_color);
    }
}

fn cable(ui: &mut egui::Ui, diagram: &mut Diagram, index: usize) {
    ui.heading("Cable");
    let color = diagram.socket_color(SocketId {
        endpoint: diagram.graph.cables[index].target,
        output: false,
    });
    let cable = &mut diagram.graph.cables[index];
    let source = &diagram.node_views[cable.source.node];
    let target = &diagram.node_views[cable.target.node];
    let output = &diagram.graph.modules[cable.source.node].kind().ports(true)[cable.source.port];
    let input = &diagram.graph.modules[cable.target.node].kind().ports(false)[cable.target.port];
    for (label, node, port) in [("From", source, output.label), ("To", target, input.label)] {
        let value = format!("{} · {port}", node.appearance.label_or(&node.title));
        ui.horizontal(|ui| {
            ui.weak(label);
            ui.add(egui::Label::new(RichText::new(&value).color(color)).truncate())
                .on_hover_text(&value);
        });
    }
    if let Some(amount) = &mut cable.amount {
        ui.horizontal(|ui| {
            let label = ui.label("Cable amount");
            ui.add(
                egui::DragValue::new(&mut amount.value)
                    .range(-amount.maximum..=amount.maximum)
                    .speed(amount.maximum / 120.0)
                    .max_decimals(2)
                    .suffix(format!(" {}", amount.unit)),
            )
            .labelled_by(label.id)
            .on_hover_text(&diagram.cable_notes[index]);
        });
    }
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
        ui.label("Finish");
        let selected = appearance.finish.map_or("Inherit", theme::Finish::label);
        egui::ComboBox::from_id_salt("surface-finish")
            .selected_text(selected)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut appearance.finish, None, "Inherit");
                for finish in theme::Finish::ALL {
                    ui.selectable_value(&mut appearance.finish, Some(finish), finish.label());
                }
            });
    });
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
