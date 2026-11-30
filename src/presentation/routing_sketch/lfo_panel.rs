//! LFO settings and waveform display for the routing canvas.

use super::waveform::{self, Shape};
use crate::instrument::{LfoParameters, controls::Parameter};
use crate::presentation::components::{ControlSurface, Knob};
use eframe::egui;

impl LfoParameters {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        surface: &ControlSurface<'_>,
        amount: f32,
        assignment: Option<&str>,
    ) -> bool {
        self.shapes(ui, surface);
        self.knobs(ui, surface, amount);
        let display = surface.display("BIPOLAR / 2 CYCLES");
        display.center_line();
        display.trace(waveform::points(
            display.plot(),
            self.phase,
            self.depth,
            |turns| self.shape.preview(turns),
        ));
        display.footer(
            &format!("{:.2} s span", 2.0 / self.rate_hz()),
            "RATE INPUT · Hz",
        );
        assignment.is_some_and(|label| surface.assignment(ui, label))
    }

    fn shapes(&mut self, ui: &mut egui::Ui, surface: &ControlSurface<'_>) {
        for (column, shape, name) in [
            (0, Shape::Sine, "SINE"),
            (1, Shape::Triangle, "TRI"),
            (2, Shape::Saw, "SAW"),
            (3, Shape::Square, "SQUARE"),
            (4, Shape::SampleHold, "S&H"),
            (5, Shape::Noise, "NOISE"),
        ] {
            let card = surface.area(18.0 + f32::from(column) * 50.0, 72.0, 47.0, 28.0);
            if surface.choice(
                ui,
                surface.choice_slot(card, column, 8),
                name,
                self.shape == shape,
                Parameter::LfoShape(shape),
            ) {
                self.shape = shape;
            }
        }
        let card = surface.area(318.0, 72.0, 48.0, 28.0);
        if surface.choice(
            ui,
            surface.choice_slot(card, 6, 8),
            if self.shared { "SHARED" } else { "VOICE" },
            self.shared,
            Parameter::LfoShared,
        ) {
            self.shared = !self.shared;
        }
        let card = surface.area(369.0, 72.0, 52.0, 28.0);
        if surface.choice(
            ui,
            surface.choice_slot(card, 7, 8),
            if self.wide_rate { "50 HZ" } else { "20 HZ" },
            self.wide_rate,
            Parameter::LfoWideRate,
        ) {
            self.wide_rate = !self.wide_rate;
        }
    }

    fn knobs(&mut self, ui: &mut egui::Ui, surface: &ControlSurface<'_>, amount: f32) {
        let defaults = Self::default();
        let specs = [
            (
                0,
                Parameter::LfoRate,
                "RATE",
                format!("{:.2} Hz", self.rate_hz()),
                defaults.rate,
                0.0,
            ),
            (
                1,
                Parameter::LfoPhase,
                "PHASE",
                format!("{:.0}°", self.phase * 360.0),
                defaults.phase,
                0.0,
            ),
            (
                2,
                Parameter::LfoDepth,
                "DEPTH",
                format!("{:.0} %", self.depth * 100.0),
                defaults.depth,
                amount,
            ),
        ];
        for ((x, parameter, label, readout, default, modulation), value) in
            specs
                .into_iter()
                .zip([&mut self.rate, &mut self.phase, &mut self.depth])
        {
            Knob {
                parameter,
                label,
                readout,
                default,
                modulation,
            }
            .show(ui, surface, surface.knob_rect(x), value);
        }
    }
}
