//! Faceplate editing of modulation cable amounts.

use super::model::Diagram;
use crate::{
    instrument::controls::Parameter,
    presentation::components::{ControlSurface, Knob},
};
use eframe::egui;

pub(super) fn show_amount(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    diagram: &mut Diagram,
    cable: usize,
    rect: egui::Rect,
    label: &str,
    readout: String,
) {
    let connection = &mut diagram.graph.cables[cable];
    let Some(amount) = &mut connection.amount else {
        unreachable!("A modulation cable has an amount")
    };
    let mut position = f32::midpoint(amount.value / amount.maximum, 1.0);
    ui.push_id((connection.source, connection.target), |ui| {
        let knob = Knob {
            parameter: None::<Parameter>,
            label,
            readout,
            default: 0.5,
            modulation: 0.0,
        };
        if knob.show(ui, surface, rect, &mut position) {
            amount.value = position.mul_add(2.0, -1.0) * amount.maximum;
        }
    });
}
