//! Knob interaction and chrome for the silent routing study.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use std::f32::consts::PI;

use crate::{
    instrument::controls::Parameter,
    presentation::{midi_learn, theme},
};

use super::{ControlDensity, ControlSurface, readout};

const START: f32 = PI * 0.75;
const SWEEP: f32 = PI * 1.5;
const RADIUS: f32 = 22.0;
const SCALE_RADIUS: f32 = RADIUS + 7.0;
const TICK_END_RADIUS: f32 = SCALE_RADIUS + 5.0;
const MODULATION_RADIUS: f32 = TICK_END_RADIUS + 3.0;
const MODULATION_WIDTH: f32 = 2.5;
pub(super) const OUTER_RADIUS: f32 = MODULATION_RADIUS + MODULATION_WIDTH * 0.5;

pub(in crate::presentation) struct Knob<'a, Binding = Parameter> {
    pub(in crate::presentation) parameter: Binding,
    pub(in crate::presentation) label: &'a str,
    pub(in crate::presentation) readout: String,
    pub(in crate::presentation) default: f32,
    pub(in crate::presentation) modulation: f32,
}

impl<Binding: Copy + Into<Option<Parameter>>> Knob<'_, Binding> {
    pub(in crate::presentation) fn show(
        &self,
        ui: &mut egui::Ui,
        surface: &ControlSurface<'_>,
        rect: Rect,
        value: &mut f32,
    ) -> bool {
        self.show_value(ui, surface, rect, value, None)
    }

    pub(in crate::presentation) fn show_stepped(
        &self,
        ui: &mut egui::Ui,
        surface: &ControlSurface<'_>,
        rect: Rect,
        value: &mut f32,
        intervals: u16,
    ) -> bool {
        self.show_value(ui, surface, rect, value, Some(f32::from(intervals)))
    }

    fn show_value(
        &self,
        ui: &mut egui::Ui,
        surface: &ControlSurface<'_>,
        rect: Rect,
        value: &mut f32,
        intervals: Option<f32>,
    ) -> bool {
        let before = value.to_bits();
        let response = ui.interact(
            rect,
            ui.scope_id().with(("module-knob", self.label)),
            Sense::click_and_drag(),
        );
        if let Some(parameter) = self.parameter.into() {
            midi_learn::attach(ui, &response, parameter);
        }
        let primary = egui::PointerButton::Primary;
        let drag_id = response.id.with("unsnapped-position");
        if response.dragged_by(primary) {
            let precision = ui.input(|input| if input.modifiers.shift { 0.1 } else { 1.0 });
            let delta = response.drag_delta().y * precision / (180.0 * surface.scale);
            if let Some(intervals) = intervals {
                let position = if response.drag_started_by(primary) {
                    *value
                } else {
                    ui.data_mut(|data| data.get_temp::<f32>(drag_id))
                        .unwrap_or(*value)
                };
                let position = (position - delta).clamp(0.0, 1.0);
                ui.data_mut(|data| data.insert_temp(drag_id, position));
                *value = (position * intervals).round() / intervals;
            } else {
                *value = (*value - delta).clamp(0.0, 1.0);
            }
        }
        if response.drag_stopped_by(primary) {
            ui.data_mut(|data| data.remove::<f32>(drag_id));
        }
        if response.double_clicked() {
            *value = self.default;
        }
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Slider,
                true,
                format!("{}: {}", self.label, self.readout),
            )
        });
        let hovering = response.hovered() || response.dragged();
        response
            .on_hover_text(format!(
                "{} · {}\nDrag vertically · Shift for precision · double-click to reset",
                self.label, self.readout
            ))
            .on_hover_cursor(egui::CursorIcon::ResizeVertical);
        self.paint(surface, rect, *value, hovering);
        value.to_bits() != before
    }

    fn paint(&self, surface: &ControlSurface<'_>, rect: Rect, value: f32, hovering: bool) {
        let painter = surface.painter;
        let scale = surface.scale;
        let center = rect.center_top() + egui::vec2(0.0, surface.density.knob_center_y() * scale);
        let radius = RADIUS * scale;
        let (indicator_width, label_offset) = match surface.density {
            ControlDensity::Standard => (2.5, 49.0),
            ControlDensity::Compact => (3.6, 46.0),
        };
        let scale_radius = SCALE_RADIUS * scale;
        let scale_stroke = Stroke::new(scale, Color32::from_white_alpha(191));
        arc(painter, center, scale_radius, 0.0, 1.0, scale_stroke);
        for step in 0_u16..=10 {
            let angle = START + SWEEP * f32::from(step) / 10.0;
            painter.line_segment(
                [
                    radial(center, scale_radius, angle),
                    radial(center, TICK_END_RADIUS * scale, angle),
                ],
                scale_stroke,
            );
        }
        let value_radius = radius + 4.0 * scale;
        arc(
            painter,
            center,
            value_radius,
            0.0,
            1.0,
            Stroke::new(3.0 * scale, theme::KNOB_TRACK),
        );
        arc(
            painter,
            center,
            value_radius,
            0.0,
            value,
            Stroke::new(3.0 * scale, surface.device.accent),
        );
        if self.modulation.abs() > f32::EPSILON {
            arc(
                painter,
                center,
                MODULATION_RADIUS * scale,
                (value - self.modulation.abs()).max(0.0),
                (value + self.modulation.abs()).min(1.0),
                Stroke::new(MODULATION_WIDTH * scale, theme::MODULATION),
            );
        }
        painter.circle_filled(
            center + egui::vec2(0.0, 4.0 * scale),
            radius + scale,
            theme::KNOB_SHADOW,
        );
        painter.circle_filled(center, radius, theme::KNOB_BASE);
        painter.circle_stroke(
            center,
            radius - 2.0 * scale,
            Stroke::new(2.0 * scale, theme::KNOB_BEVEL),
        );
        painter.circle_filled(center, radius - 5.0 * scale, surface.device.knob);
        painter.circle_stroke(
            center - egui::vec2(0.0, scale),
            radius - 6.0 * scale,
            Stroke::new(
                scale,
                if hovering {
                    surface.device.accent
                } else {
                    theme::KNOB_HIGHLIGHT
                },
            ),
        );
        let angle = START + SWEEP * value;
        painter.line_segment(
            [
                radial(center, radius * 0.43, angle),
                radial(center, radius * 0.83, angle),
            ],
            Stroke::new(indicator_width * scale, Color32::WHITE),
        );
        painter.text(
            center + egui::vec2(0.0, label_offset * scale),
            Align2::CENTER_CENTER,
            self.label,
            FontId::monospace(surface.font_size(10.0, 9.0)),
            surface.knob_label_color(),
        );
        self.paint_readout(surface, rect, center);
    }

    fn paint_readout(&self, surface: &ControlSurface<'_>, rect: Rect, center: Pos2) {
        let painter = surface.painter;
        let scale = surface.scale;
        let size = surface.font_size(12.0, 10.0);
        match surface.density {
            ControlDensity::Standard => {
                painter.text(
                    center + egui::vec2(0.0, 66.0 * scale),
                    Align2::CENTER_CENTER,
                    &self.readout,
                    FontId::monospace(size),
                    theme::TEXT,
                );
            }
            ControlDensity::Compact => {
                let frame = Rect::from_min_size(
                    rect.min,
                    egui::vec2(rect.width(), ControlDensity::READOUT_HEIGHT * scale),
                );
                readout(painter, frame, surface.device, &self.readout, size, scale);
            }
        }
    }
}

fn radial(center: Pos2, radius: f32, angle: f32) -> Pos2 {
    center + egui::vec2(angle.cos(), angle.sin()) * radius
}

fn arc(painter: &egui::Painter, center: Pos2, radius: f32, from: f32, to: f32, stroke: Stroke) {
    let points = (0_u16..=48)
        .map(|step| {
            radial(
                center,
                radius,
                START + SWEEP * (from + (to - from) * f32::from(step) / 48.0),
            )
        })
        .collect();
    painter.add(egui::Shape::line(points, stroke));
}
