//! Edits one module's authored parameters through the shared controls.

use eframe::egui;

use super::{
    cable_control, filter_panel,
    model::{Diagram, Endpoint, ModuleKind, ModuleSettings, Selection},
    percussion_panel, routing_switch_panel, utility_panels,
};
use crate::{
    application::audition::{FILTER_TRACKING_INPUT, OSCILLATOR_SYNC_INPUT},
    presentation::{
        components::{ControlDensity, ControlSurface},
        midi_learn,
    },
};

fn tracking_connected(diagram: &Diagram, index: usize) -> bool {
    diagram.node(index).kind() == ModuleKind::Filter
        && diagram
            .incoming(Endpoint {
                node: index,
                port: FILTER_TRACKING_INPUT,
            })
            .is_some()
}

pub(super) fn show(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    diagram: &mut Diagram,
    index: usize,
    select_cable: bool,
) {
    let node = &diagram.node(index);
    let scope = midi_learn::module_scope(ui, index, node.title);
    if node.kind() == ModuleKind::RoutingSwitch {
        ui.scope_builder(scope, |ui| {
            routing_switch_panel::show(ui, surface, diagram, index);
        });
        return;
    }

    if node.kind() == ModuleKind::Filter {
        ui.scope_builder(scope, |ui| show_filter(ui, surface, diagram, index));
        return;
    }

    let primary_cable = node
        .kind()
        .assignment_port()
        .and_then(|port| diagram.incoming(Endpoint { node: index, port }));
    let width_cable = if matches!(node.settings, ModuleSettings::Oscillator(osc) if osc.shape.has_pulse())
    {
        diagram.incoming(Endpoint {
            node: index,
            port: 3,
        })
    } else {
        None
    };
    let sync_connected = node.kind() == ModuleKind::Oscillator
        && diagram
            .incoming(Endpoint {
                node: index,
                port: OSCILLATOR_SYNC_INPUT,
            })
            .is_some();
    let cable_index = width_cable.or(primary_cable);
    let amount_for =
        |cable: Option<usize>| cable.and_then(|i| diagram.graph.cables[i].amount.as_ref());
    let phase_amount = amount_for(primary_cable).map_or(0.0, |amount| amount.value);
    let width_amount = amount_for(width_cable).map_or(0.0, |amount| amount.value);
    let assignment = if select_cable { cable_index } else { None }.map(|i| {
        let cable = &diagram.graph.cables[i];
        let source = diagram.node(cable.source.node).label();
        let target = node.kind().ports(false)[cable.target.port].label;
        let suffix = cable.amount.as_ref().map_or_else(String::new, |amount| {
            format!("    {:+.2} {}", amount.value, amount.unit)
        });
        format!("●  {source} → {target}{suffix}")
    });
    let clicked = ui
        .scope_builder(scope, |ui| match &mut diagram.graph.modules[index] {
            ModuleSettings::Oscillator(preview) => preview.show(
                ui,
                surface,
                phase_amount,
                width_amount,
                sync_connected,
                assignment.as_deref(),
            ),
            ModuleSettings::Lfo(preview) => {
                preview.show(ui, surface, phase_amount, assignment.as_deref())
            }
            ModuleSettings::Envelope(preview) => preview.show(ui, surface, assignment.as_deref()),
            ModuleSettings::Percussion(settings) => {
                percussion_panel::show(ui, surface, settings);
                false
            }
            ModuleSettings::PitchSweep(sweep) => {
                utility_panels::pitch_sweep(ui, surface, sweep);
                false
            }
            ModuleSettings::LevelPan { level, pan } => {
                utility_panels::level_pan(ui, surface, level, pan);
                false
            }
            ModuleSettings::NoteToPitch(tuning) => {
                utility_panels::note_to_pitch(ui, surface, tuning);
                false
            }
            ModuleSettings::MonoMixer(gains) => {
                utility_panels::mono_mixer(ui, surface, gains);
                false
            }
            _ => false,
        })
        .inner;
    if clicked && let Some(i) = cable_index {
        diagram.selected = Some(Selection::Cable(i));
    }
}

fn show_filter(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    diagram: &mut Diagram,
    index: usize,
) {
    let tracking = tracking_connected(diagram, index);
    let envelope = matches!(surface.density, ControlDensity::Compact)
        .then(|| filter_panel::envelope_cable(diagram, index))
        .flatten();
    let ModuleSettings::Filter(authored) = &mut diagram.graph.modules[index] else {
        unreachable!("A filter panel requires a filter module");
    };
    authored.show(ui, surface, tracking, envelope.is_some());
    let rect = authored.envelope_knob(surface);
    if let Some(cable) = envelope {
        let readout = diagram.graph.cables[cable]
            .amount
            .as_ref()
            .map_or_else(String::new, |amount| format!("{:+.2} oct", amount.value));
        cable_control::show_amount(ui, surface, diagram, cable, rect, "ENV AMOUNT", readout);
    }
}
