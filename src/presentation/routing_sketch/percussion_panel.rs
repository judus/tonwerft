//! Editable oscillator and sweep controls for a triggered percussion source.

use crate::{
    instrument::controls::Parameter,
    percussion::{Direction, Mode, Settings},
    presentation::components::{ControlSurface, Knob},
};
use eframe::egui;

const KNOB_TOP: f32 = 140.0;

pub(super) fn show(ui: &mut egui::Ui, surface: &ControlSurface<'_>, settings: &mut Settings) {
    for (column, (mode, label)) in (0_u16..).zip(
        Mode::ALL
            .into_iter()
            .zip(["A SINE", "B FM", "C PAIR", "D HIT", "E FM+N", "F NOISE"]),
    ) {
        let rect = surface.area(16.0 + f32::from(column) * 68.0, 72.0, 64.0, 28.0);
        if surface.choice(
            ui,
            surface.choice_slot(rect, column, 6),
            label,
            settings.mode == mode,
            Parameter::PercussionMode(mode),
        ) {
            settings.mode = mode;
        }
    }
    for (column, direction) in (0_u16..).zip(Direction::ALL) {
        let rect = surface.area(16.0 + f32::from(column) * 136.0, 105.0, 132.0, 26.0);
        if surface.choice(
            ui,
            surface.secondary_choice_slot(rect, column, 3),
            direction.label(),
            settings.direction == direction && settings.mode != Mode::Dynamic,
            Parameter::PercussionSweep(direction),
        ) {
            settings.direction = direction;
        }
    }
    let defaults = Settings::default();
    let readings = [
        (
            Parameter::PercussionTune,
            "TUNE",
            format!("{:.1} Hz", settings.hz()),
            defaults.tune,
        ),
        (
            Parameter::PercussionFine,
            "FINE",
            format!("{:+.0} cents", settings.cents()),
            defaults.fine,
        ),
        (
            Parameter::PercussionRange,
            "SWEEP RANGE",
            format!("{:.1} st", settings.semitones()),
            defaults.sweep_range,
        ),
        (
            Parameter::PercussionTime,
            "SWEEP TIME",
            format!("{:.0} ms", settings.sweep_ms()),
            defaults.sweep_time,
        ),
    ];
    for (column, ((parameter, label, readout, default), value)) in
        (0_u16..).zip(readings.into_iter().zip([
            &mut settings.tune,
            &mut settings.fine,
            &mut settings.sweep_range,
            &mut settings.sweep_time,
        ]))
    {
        let rect = surface.area(20.0 + f32::from(column) * 100.0, KNOB_TOP, 96.0, 112.0);
        Knob {
            parameter,
            label,
            readout,
            default,
            modulation: 0.0,
        }
        .show(ui, surface, surface.knob_slot(rect, column, 4), value);
    }
}
