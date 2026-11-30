//! Interactive oscillator display and authored voice settings.

use crate::instrument::{OscillatorParameters, controls::Parameter};
use crate::{
    oscillator::{PULSE_WIDTH_RANGE, TRANSPOSE_RANGE, WaveSwitch, Waveform},
    presentation::components::{ControlSurface, Knob},
};
use eframe::egui;
use std::f32::consts::TAU;

use super::waveform;

impl OscillatorParameters {
    pub(super) fn knob_rect(&self, surface: &ControlSurface<'_>, column: u16) -> egui::Rect {
        let count =
            5 + u16::from(self.shape.has_pulse()) + u16::from(self.shape == Waveform::SawPulse);
        let card = surface.knob_row(12.0 + f32::from(column) * 82.0, 76.0);
        surface.knob_slot(card, column, count)
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        surface: &ControlSurface<'_>,
        phase_amount: f32,
        width_amount: f32,
        sync_connected: bool,
        assignment: Option<&str>,
    ) -> bool {
        let combined = matches!(self.shape, Waveform::Combined { .. });
        let choices = if combined { 4 } else { 5 };
        let count = choices + u16::from(sync_connected);
        if combined {
            self.wave_switches(ui, surface, count);
        } else {
            self.shape_selector(ui, surface, count);
        }
        if sync_connected
            && surface.choice(
                ui,
                Self::wave_choice(surface, choices, count),
                if self.sync_enabled {
                    "SYNC ON"
                } else {
                    "SYNC OFF"
                },
                self.sync_enabled,
                Parameter::OscillatorSync,
            )
        {
            self.sync_enabled = !self.sync_enabled;
        }
        self.knobs(ui, surface, phase_amount);
        self.transpose_knob(ui, surface);
        if self.shape.has_pulse() {
            self.width_knob(ui, surface, width_amount);
        }
        if self.shape == Waveform::SawPulse {
            let area = self.knob_rect(surface, 6);
            Knob {
                parameter: Parameter::PulseMix,
                label: "PULSE MIX",
                readout: format!("{:.0}% pulse", self.pulse_mix * 100.0),
                default: Self::default().pulse_mix,
                modulation: 0.0,
            }
            .show(ui, surface, area, &mut self.pulse_mix);
        }
        self.waveform(surface);
        assignment.is_some_and(|label| surface.assignment(ui, label))
    }

    fn shape_selector(&mut self, ui: &mut egui::Ui, surface: &ControlSurface<'_>, count: u16) {
        for (column, shape, name) in [
            (0, Waveform::Sine, "SINE"),
            (1, Waveform::Saw, "SAW"),
            (2, Waveform::Pulse, "PULSE"),
            (3, Waveform::SawPulse, "MIX"),
            (4, Waveform::COMBINED_SAW, "SWITCHES"),
        ] {
            if surface.choice(
                ui,
                Self::wave_choice(surface, column, count),
                name,
                self.shape == shape,
                Parameter::OscillatorShape(shape),
            ) {
                self.shape = shape;
            }
        }
    }

    fn wave_switches(&mut self, ui: &mut egui::Ui, surface: &ControlSurface<'_>, count: u16) {
        for (column, wave) in [
            (0, WaveSwitch::Saw),
            (1, WaveSwitch::Triangle),
            (2, WaveSwitch::Pulse),
        ] {
            if surface.choice(
                ui,
                Self::wave_choice(surface, column, count),
                wave.label(),
                wave.enabled(self.shape),
                Parameter::OscillatorWave(wave),
            ) {
                wave.toggle(&mut self.shape);
            }
        }
        if surface.choice(
            ui,
            Self::wave_choice(surface, 3, count),
            "BASIC",
            false,
            Parameter::OscillatorShape(Waveform::Sine),
        ) {
            self.shape = Waveform::Sine;
        }
    }

    fn wave_choice(surface: &ControlSurface<'_>, column: u16, count: u16) -> egui::Rect {
        let width = 560.0 / f32::from(count);
        let card = surface.area(13.0 + f32::from(column) * width, 72.0, width - 4.0, 28.0);
        surface.choice_slot(card, column, count)
    }

    fn knobs(&mut self, ui: &mut egui::Ui, surface: &ControlSurface<'_>, depth: f32) {
        let defaults = Self::default();
        let knobs = [
            (
                Parameter::OscillatorPitch,
                "PITCH",
                format!("{:.1} Hz", self.pitch_hz()),
                defaults.pitch,
                0.0,
            ),
            (
                Parameter::OscillatorPhase,
                "START PHASE",
                format!("{:.0}°", self.phase * 360.0),
                defaults.phase,
                depth / TAU,
            ),
            (
                Parameter::OscillatorLevel,
                "LEVEL",
                format!("{:.1} dB", self.level_db()),
                defaults.level,
                0.0,
            ),
        ];
        let areas = [0, 1, 2].map(|column| self.knob_rect(surface, column));
        for (((parameter, label, readout, default, modulation), value), area) in knobs
            .into_iter()
            .zip([&mut self.pitch, &mut self.phase, &mut self.level])
            .zip(areas)
        {
            Knob {
                parameter,
                label,
                readout,
                default,
                modulation,
            }
            .show(ui, surface, area, value);
        }

        let mut position = (self.detune + 50.0) / 100.0;
        let knob = Knob {
            parameter: Parameter::FineTune,
            label: "FINE TUNE",
            readout: format!("{:+.1} cents", self.detune),
            default: 0.5,
            modulation: 0.0,
        };
        if knob.show(ui, surface, self.knob_rect(surface, 3), &mut position) {
            self.detune = position.mul_add(100.0, -50.0);
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "The snapped position maps to a whole semitone in the range -30 to +30."
    )]
    fn transpose_knob(&mut self, ui: &mut egui::Ui, surface: &ControlSurface<'_>) {
        let min = *TRANSPOSE_RANGE.start();
        let intervals = min.abs_diff(*TRANSPOSE_RANGE.end());
        let span = f32::from(intervals);
        let mut position = f32::from(self.transpose - min) / span;
        let knob = Knob {
            parameter: Parameter::Transpose,
            label: "TRANSPOSE",
            readout: format!("{:+} st", self.transpose),
            default: 0.5,
            modulation: 0.0,
        };
        if knob.show_stepped(
            ui,
            surface,
            self.knob_rect(surface, 4),
            &mut position,
            intervals,
        ) {
            self.transpose = (position * span).round() as i16 + min;
        }
    }

    fn width_knob(&mut self, ui: &mut egui::Ui, surface: &ControlSurface<'_>, amount: f32) {
        let min = *PULSE_WIDTH_RANGE.start();
        let max = *PULSE_WIDTH_RANGE.end();
        let span = max - min;
        let mut value = (self.pulse_width - min) / span;
        let knob = Knob {
            parameter: Parameter::PulseWidth,
            label: "PULSE WIDTH",
            readout: format!("{:.1}%", self.pulse_width * 100.0),
            default: (0.5 - min) / span,
            modulation: amount / (span * 100.0),
        };
        if knob.show(ui, surface, self.knob_rect(surface, 5), &mut value) {
            self.pulse_width = value.mul_add(span, min).clamp(min, max);
        }
    }

    fn waveform(&self, surface: &ControlSurface<'_>) {
        let display = surface.display("NORMALIZED / 2 CYCLES");
        display.center_line();
        display.trace(waveform::points(display.plot(), self.phase, 1.0, |turns| {
            self.shape
                .preview_sample(turns, self.pulse_width, self.pulse_mix)
        }));
        display.footer("", "SHAPE PREVIEW");
    }
}
