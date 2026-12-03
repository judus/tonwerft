//! Shared stereo effect controls.

use eframe::egui::{self, Align2, FontId, Rect, Sense, Stroke, StrokeKind};

use crate::{
    effects::{Kind, Settings},
    instrument::{ModuleKind, controls::Parameter},
    playback::rack::{effects::Id, mix::Meters},
    presentation::{
        components::{ControlSurface, Knob},
        theme::{self, DeviceTheme},
    },
};

#[derive(Clone, Copy)]
pub(super) struct ModuleMeters<'a> {
    pub(super) device: usize,
    pub(super) snapshot: &'a Meters,
}

impl ModuleMeters<'_> {
    pub(super) fn gain_reduction(self, node: usize) -> f64 {
        self.snapshot.gain_reduction(Id::Module {
            device: self.device,
            node,
        })
    }
}

pub(super) fn title(kind: Kind) -> &'static str {
    ModuleKind::for_effect(kind).display().title
}

pub(super) fn show(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    settings: &mut Settings,
    wet_label: &str,
) {
    let [first, second, third, fourth] = settings.knobs;
    let percent = |value: f32| format!("{:.0}%", value * 100.0);
    let mix = (wet_label, percent(fourth));
    let controls = match settings.kind {
        Kind::Delay => [
            ("TIME", format!("{:.0} ms", Settings::delay_ms(first))),
            ("FEEDBACK", percent(Settings::feedback(second))),
            ("DAMPING", percent(third)),
            mix,
        ],
        Kind::Reverb => [
            ("DECAY", format!("{:.2} s", Settings::decay_seconds(first))),
            (
                "PRE-DELAY",
                format!("{:.0} ms", Settings::predelay_ms(second)),
            ),
            ("DAMPING", percent(third)),
            mix,
        ],
        Kind::Chorus => [
            ("RATE", format!("{:.2} Hz", Settings::chorus_hz(first))),
            (
                "DEPTH",
                format!("{:.1} ms", Settings::chorus_depth_ms(second)),
            ),
            ("SPREAD", percent(third)),
            mix,
        ],
        Kind::Compressor => [
            (
                "THRESHOLD",
                format!("{:.1} dB", Settings::threshold_db(first)),
            ),
            ("RATIO", format!("{:.1}:1", Settings::ratio(second))),
            ("ATTACK", format!("{:.1} ms", Settings::attack_ms(third))),
            ("RELEASE", format!("{:.0} ms", Settings::release_ms(fourth))),
        ],
    };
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

#[expect(
    clippy::cast_possible_truncation,
    reason = "The normalized meter position fits in the UI coordinate type."
)]
pub(super) fn meter(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    area: Rect,
    device: &DeviceTheme,
    zoom: f32,
    reduction: f64,
) {
    let frame = Rect::from_center_size(
        area.center(),
        egui::vec2(area.width() - 16.0 * zoom, (40.0 * zoom).min(area.height())),
    );
    let db = 20.0 * (1.0 - reduction).max(1.0e-9).recip().log10();
    let readout = format!("{db:.1} dB");
    ui.interact(frame, ui.scope_id().with("gain-reduction"), Sense::hover())
        .accessible_name(format!("Gain reduction: {readout}"));

    painter.rect_filled(frame, theme::DISPLAY_RADIUS, device.screen);
    painter.rect_stroke(
        frame,
        theme::DISPLAY_RADIUS,
        Stroke::new(zoom, theme::DISPLAY_BORDER),
        StrokeKind::Inside,
    );
    let inset = frame.shrink2(egui::vec2(9.0, 0.0) * zoom);
    let color = device.accent.lerp_to_gamma(theme::TEXT, 0.32);
    let font = FontId::monospace((10.0 * zoom).max(1.0));
    painter.text(
        inset.left_top() + egui::vec2(0.0, 7.0 * zoom),
        Align2::LEFT_TOP,
        "GAIN REDUCTION",
        font.clone(),
        color,
    );
    painter.text(
        inset.right_top() + egui::vec2(0.0, 7.0 * zoom),
        Align2::RIGHT_TOP,
        readout,
        font,
        color,
    );
    let rail = Rect::from_x_y_ranges(
        inset.x_range(),
        (frame.bottom() - 16.0 * zoom)..=(frame.bottom() - 7.0 * zoom),
    );
    let fraction = (db / 24.0).clamp(0.0, 1.0) as f32;
    painter.rect_filled(rail, 1, device.screen_grid);
    if fraction > 0.0 {
        let fill =
            Rect::from_min_size(rail.min, egui::vec2(fraction * rail.width(), rail.height()));
        painter.rect_filled(fill, 1, device.accent);
    }
    for tick in [0.25, 0.5, 0.75] {
        let x = egui::lerp(rail.x_range(), tick);
        painter.vline(x, rail.y_range(), Stroke::new(zoom, device.screen));
    }
}
