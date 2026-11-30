//! Authored settings and compact controls for the multimode filter.

use super::model::{Diagram, ModuleKind};
use crate::instrument::{FilterParameters, controls::Parameter};
use crate::{
    filter::{KeyTracking, Response},
    presentation::components::{ControlSurface, Knob},
};
use eframe::egui;

const KNOB_HEIGHT: f32 = 115.0;

pub(super) fn envelope_cable(diagram: &Diagram, filter: usize) -> Option<usize> {
    let mut matches = diagram
        .graph
        .cables
        .iter()
        .enumerate()
        .filter(|(_, cable)| {
            cable.target.node == filter
                && cable.target.port == 1
                && diagram.node(cable.source.node).kind() == ModuleKind::Envelope
        });
    let index = matches.next()?.0;
    matches.next().is_none().then_some(index)
}

impl FilterParameters {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        surface: &ControlSurface<'_>,
        tracking_connected: bool,
        has_envelope_amount: bool,
    ) {
        let cutoff_hz = self.cutoff_hz();
        let readout = if cutoff_hz >= 1000.0 {
            format!("{:.2} kHz", cutoff_hz / 1000.0)
        } else {
            format!("{cutoff_hz:.0} Hz")
        };
        let defaults = Self::default();
        for (column, label, mode) in [
            (0, "LP–HP", Response::LowHigh),
            (1, "BP", Response::BandPass),
            (2, "LP 24", Response::LowPass24),
            (3, "RES LP 24", Response::ResonantLowPass24),
        ] {
            if surface.choice(
                ui,
                surface.choice_slot(
                    surface.area(12.0 + f32::from(column) * 73.0, 177.0, 69.0, 23.0),
                    column,
                    4,
                ),
                label,
                self.response == mode,
                Parameter::FilterMode(mode),
            ) {
                self.response = mode;
            }
        }
        if tracking_connected {
            self.tracking_controls(ui, surface);
        }
        let count = self.knob_count(has_envelope_amount);
        for (column, x, parameter, label, readout, default, value) in [
            (
                0,
                9.0,
                Parameter::Cutoff,
                "CUTOFF",
                readout,
                defaults.cutoff,
                &mut self.cutoff,
            ),
            (
                1,
                105.0,
                Parameter::Resonance,
                "RESONANCE",
                format!("{:.0}%", self.resonance * 100.0),
                defaults.resonance,
                &mut self.resonance,
            ),
        ] {
            Knob {
                parameter,
                label,
                readout,
                default,
                modulation: 0.0,
            }
            .show(
                ui,
                surface,
                surface.knob_slot(surface.area(x, 62.0, 96.0, KNOB_HEIGHT), column, count),
                value,
            );
        }
        if self.response == Response::LowHigh {
            Knob {
                parameter: Parameter::FilterMix,
                label: "LP ↔ HP",
                readout: format!("{:.0}% HP", self.low_high * 100.0),
                default: defaults.low_high,
                modulation: 0.0,
            }
            .show(
                ui,
                surface,
                surface.knob_slot(surface.area(201.0, 62.0, 96.0, KNOB_HEIGHT), 2, count),
                &mut self.low_high,
            );
        }
    }

    fn knob_count(self, with_envelope: bool) -> u16 {
        2 + u16::from(self.response == Response::LowHigh) + u16::from(with_envelope)
    }

    pub(super) fn envelope_knob(self, surface: &ControlSurface<'_>) -> egui::Rect {
        let count = self.knob_count(true);
        surface.knob_slot(
            surface.area(201.0, 62.0, 96.0, KNOB_HEIGHT),
            count - 1,
            count,
        )
    }

    fn tracking_controls(&mut self, ui: &mut egui::Ui, surface: &ControlSurface<'_>) {
        for (column, label, mode) in [
            (0, "KEY OFF", KeyTracking::Off),
            (1, "KEY HALF", KeyTracking::Half),
            (2, "KEY FULL", KeyTracking::Full),
        ] {
            let area = surface.area(12.0 + f32::from(column) * 97.0, 207.0, 92.0, 23.0);
            if surface.choice(
                ui,
                surface.secondary_choice_slot(area, column, 3),
                label,
                self.tracking == mode,
                Parameter::FilterTracking(mode),
            ) {
                self.tracking = mode;
            }
        }
    }
}
