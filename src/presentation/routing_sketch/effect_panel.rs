//! Shared Delay and Reverb knob controls.

use eframe::egui;

use crate::{
    effects::{Kind, Settings},
    instrument::{ModuleKind, controls::Parameter},
    presentation::components::{ControlSurface, Knob},
};

pub(super) fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Delay => ModuleKind::Delay.display().title,
        Kind::Reverb => ModuleKind::Reverb.display().title,
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    settings: &mut Settings,
    wet_label: &str,
) {
    let [first, second, damping, mix] = settings.knobs;
    let percent = |value: f32| format!("{:.0}%", value * 100.0);
    let pairs = match settings.kind {
        Kind::Delay => [
            ("TIME", format!("{:.0} ms", Settings::delay_ms(first))),
            ("FEEDBACK", percent(Settings::feedback(second))),
        ],
        Kind::Reverb => [
            ("DECAY", format!("{:.2} s", Settings::decay_seconds(first))),
            (
                "PRE-DELAY",
                format!("{:.0} ms", Settings::predelay_ms(second)),
            ),
        ],
    };
    let controls = pairs
        .into_iter()
        .chain([("DAMPING", percent(damping)), (wet_label, percent(mix))]);
    let defaults = Settings::new(settings.kind);
    for ((column, (label, readout)), (value, default)) in (0..4)
        .zip(controls)
        .zip(settings.knobs.iter_mut().zip(defaults.knobs))
    {
        Knob {
            parameter: None::<Parameter>,
            label,
            readout,
            default,
            modulation: 0.0,
        }
        .show(ui, surface, surface.knob_slot(column, 4), value);
    }
}
