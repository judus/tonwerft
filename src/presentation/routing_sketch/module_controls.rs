//! Edits one module's authored parameters through the shared controls.

use eframe::egui;

use super::{
    cable_control, effect_panel, filter_panel,
    model::{Diagram, Endpoint, ModuleKind, ModuleSettings},
    percussion_panel, routing_switch_panel, utility_panels,
};
use crate::{
    application::audition::{FILTER_TRACKING_INPUT, OSCILLATOR_SYNC_INPUT},
    presentation::{components::ControlSurface, midi_learn},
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
    show_disconnected_switches: bool,
    meters: effect_panel::ModuleMeters<'_>,
) {
    let node = &diagram.node(index);
    let scope = midi_learn::module_scope(ui, index, node.title);
    if node.kind() == ModuleKind::RoutingSwitch {
        ui.scope_builder(scope, |ui| {
            routing_switch_panel::show(ui, surface, diagram, index, show_disconnected_switches);
        });
        return;
    }

    if node.kind() == ModuleKind::Filter {
        ui.scope_builder(scope, |ui| show_filter(ui, surface, diagram, index));
        return;
    }

    let amount_for = |port| {
        diagram
            .incoming(Endpoint { node: index, port })
            .and_then(|cable| diagram.graph.cables[cable].amount.as_ref())
            .map_or(0.0, |amount| amount.value)
    };
    let modulation_amount = match node.kind() {
        ModuleKind::Lfo | ModuleKind::Oscillator => amount_for(1),
        _ => 0.0,
    };
    let width_amount = match node.settings {
        ModuleSettings::Oscillator(osc) if osc.shape.has_pulse() => amount_for(3),
        _ => 0.0,
    };
    let sync_connected = node.kind() == ModuleKind::Oscillator
        && diagram
            .incoming(Endpoint {
                node: index,
                port: OSCILLATOR_SYNC_INPUT,
            })
            .is_some();
    ui.scope_builder(scope, |ui| match &mut diagram.graph.modules[index] {
        ModuleSettings::Oscillator(preview) => {
            preview.show(ui, surface, modulation_amount, width_amount, sync_connected);
        }
        ModuleSettings::Lfo(preview) => preview.show(ui, surface, modulation_amount),
        ModuleSettings::Envelope(preview) => preview.show(ui, surface),
        ModuleSettings::Percussion(settings) => percussion_panel::show(ui, surface, settings),
        ModuleSettings::PitchSweep(sweep) => utility_panels::pitch_sweep(ui, surface, sweep),
        ModuleSettings::LevelPan { level, pan } => {
            utility_panels::level_pan(ui, surface, level, pan);
        }
        ModuleSettings::NoteToPitch(tuning) => utility_panels::note_to_pitch(ui, surface, tuning),
        ModuleSettings::MonoMixer(gains) => utility_panels::mono_mixer(ui, surface, gains),
        ModuleSettings::StereoEffect(settings) => {
            if settings.kind == crate::effects::Kind::Compressor {
                effect_panel::meter(
                    ui,
                    surface.painter,
                    surface.slots.upper(),
                    surface.device,
                    surface.slots.zoom(),
                    meters.gain_reduction(index),
                );
            }
            effect_panel::show(ui, surface, settings, "MIX");
        }
        _ => {}
    });
}

fn show_filter(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    diagram: &mut Diagram,
    index: usize,
) {
    let tracking = tracking_connected(diagram, index);
    let envelope = filter_panel::envelope_cable(diagram, index);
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
