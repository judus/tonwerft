//! On-surface controls for the pitch sweep and mono mixer.

use crate::{
    instrument::{TuningParameters, controls::Parameter},
    oscillator::MAX_GLIDE_MS,
    pitch_sweep::PitchSweep,
    presentation::components::{ControlSurface, Knob},
    voice_graph::MONO_INPUTS,
};
use eframe::egui;

pub(super) fn note_to_pitch(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    tuning: &mut TuningParameters,
) {
    let mut glide = (tuning.glide_ms / MAX_GLIDE_MS).sqrt();
    let mut tune = tuning.cents.mul_add(0.005, 0.5);
    for (column, x, parameter, label, readout, default, value) in [
        (
            0,
            8.0,
            Parameter::Glide,
            "GLIDE",
            format!("{:.0} ms", tuning.glide_ms),
            0.0,
            &mut glide,
        ),
        (
            1,
            110.0,
            Parameter::MasterTune,
            "MASTER TUNE",
            format!("{:+.0} cents", tuning.cents),
            0.5,
            &mut tune,
        ),
    ] {
        let knob = Knob {
            parameter,
            label,
            readout,
            default,
            modulation: 0.0,
        };
        if knob.show(
            ui,
            surface,
            surface.knob_slot(surface.area(x, 62.0, 92.0, 112.0), column, 2),
            value,
        ) {
            match parameter {
                Parameter::Glide => tuning.glide_ms = value.powi(2) * MAX_GLIDE_MS,
                Parameter::MasterTune => tuning.cents = value.mul_add(200.0, -100.0),
                _ => unreachable!("The tuning module has glide and master tune controls"),
            }
        }
    }
}

pub(super) fn level_pan(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    level: &mut f32,
    pan: &mut f32,
) {
    let balance = pan.mul_add(2.0, -1.0);
    for (column, x, parameter, label, readout, default, value) in [
        (
            0,
            14.0,
            Parameter::Level,
            "LEVEL",
            format!("{:.1} dB", level.mul_add(60.0, -60.0)),
            1.0,
            level,
        ),
        (
            1,
            120.0,
            Parameter::Pan,
            "PAN",
            format!("{:+.0}%", balance * 100.0),
            0.5,
            pan,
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
            surface.knob_slot(surface.area(x, 65.0, 96.0, 112.0), column, 2),
            value,
        );
    }
}

pub(super) fn mono_mixer(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    gains: &mut [f32; MONO_INPUTS],
) {
    for ((column, x, parameter, label), gain) in [
        (0, 12.0, Parameter::MixOne, "INPUT 1"),
        (1, 114.0, Parameter::MixTwo, "INPUT 2"),
        (2, 216.0, Parameter::MixThree, "INPUT 3"),
    ]
    .into_iter()
    .zip(gains)
    {
        Knob {
            parameter,
            label,
            readout: format!("{:.0}%", *gain * 100.0),
            default: crate::instrument::DEFAULT_MIXER_GAIN,
            modulation: 0.0,
        }
        .show(
            ui,
            surface,
            surface.knob_slot(surface.area(x, 65.0, 96.0, 112.0), column, 3),
            gain,
        );
    }
}

pub(super) fn pitch_sweep(ui: &mut egui::Ui, surface: &ControlSurface<'_>, sweep: &mut PitchSweep) {
    let defaults = PitchSweep::default();
    for (column, (x, key, label, unit, range, default, parameter)) in (0_u16..).zip([
        (
            12.0,
            Parameter::SweepStart,
            "START",
            "Hz",
            PitchSweep::FREQUENCY,
            defaults.start_hz,
            &mut sweep.start_hz,
        ),
        (
            112.0,
            Parameter::SweepEnd,
            "END",
            "Hz",
            PitchSweep::FREQUENCY,
            defaults.end_hz,
            &mut sweep.end_hz,
        ),
        (
            212.0,
            Parameter::SweepTime,
            "TIME",
            "ms",
            PitchSweep::TIME,
            defaults.time_ms,
            &mut sweep.time_ms,
        ),
    ]) {
        let min = *range.start();
        let max = *range.end();
        let ratio = max / min;
        let normalized = |value: f32| (value / min).ln() / ratio.ln();
        let mut position = normalized(*parameter);
        let knob = Knob {
            parameter: key,
            label,
            readout: format!("{parameter:.0} {unit}"),
            default: normalized(default),
            modulation: 0.0,
        };
        if knob.show(
            ui,
            surface,
            surface.knob_slot(surface.area(x, 65.0, 96.0, 112.0), column, 3),
            &mut position,
        ) {
            *parameter = (min * ratio.powf(position)).clamp(min, max);
        }
    }
}
