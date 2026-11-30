//! Normalized shape illustrations shared by the oscillator and LFO cards.

pub(super) use crate::lfo::Shape;
use eframe::egui::{self, Pos2, Rect};

pub(super) fn points(plot: Rect, phase: f32, depth: f32, sample: impl Fn(f64) -> f64) -> Vec<Pos2> {
    (0_u16..=384)
        .map(|step| {
            let t = f32::from(step) / 384.0;
            #[allow(
                clippy::cast_possible_truncation,
                reason = "Waveform samples are bounded to ±1 and egui uses f32 coordinates."
            )]
            let height = sample(f64::from(t * 2.0 + phase)) as f32;
            egui::pos2(
                egui::lerp(plot.x_range(), t),
                plot.center().y - height * plot.height() * 0.44 * depth,
            )
        })
        .collect()
}
