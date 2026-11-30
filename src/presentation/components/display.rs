use eframe::egui::{self, Align2, FontId, Pos2, Rect, Stroke, StrokeKind};

use crate::presentation::theme::{self, DeviceTheme};

pub(super) const BEZEL_WIDTH: f32 = 2.0;

pub(in crate::presentation) fn readout(
    painter: &egui::Painter,
    frame: Rect,
    device: &DeviceTheme,
    text: &str,
    size: f32,
    scale: f32,
) {
    painter.rect_filled(frame, theme::DISPLAY_RADIUS, device.screen);
    painter.rect_stroke(
        frame,
        theme::DISPLAY_RADIUS,
        Stroke::new(1.0, theme::DISPLAY_BORDER),
        StrokeKind::Inside,
    );
    let color = theme::MODULATION.lerp_to_gamma(theme::TEXT, 0.25);
    let mut label = painter.layout_no_wrap(text.to_owned(), FontId::monospace(size), color);
    let available = frame.width() - 6.0 * scale;
    if label.size().x > available {
        let fit = size * available / label.size().x;
        label = painter.layout_no_wrap(text.to_owned(), FontId::monospace(fit), color);
    }
    painter.galley(frame.center() - label.size() * 0.5, label, color);
}

/// Recessed display frame with a plot area and shared captions.
pub(in crate::presentation) struct Display<'a> {
    painter: &'a egui::Painter,
    rect: Rect,
    scale: f32,
    caption_size: f32,
    device: &'a DeviceTheme,
}

impl<'a> Display<'a> {
    pub(super) fn new(
        painter: &'a egui::Painter,
        rect: Rect,
        scale: f32,
        caption_size: f32,
        device: &'a DeviceTheme,
        title: &str,
    ) -> Self {
        painter.rect_filled(
            rect.expand(BEZEL_WIDTH * scale),
            theme::DISPLAY_RADIUS,
            theme::KNOB_BASE,
        );
        painter.rect_filled(rect, theme::DISPLAY_RADIUS, device.screen);
        for step in 1_u16..8 {
            let x = egui::lerp(rect.x_range(), f32::from(step) / 8.0);
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                Stroke::new(scale, device.screen_grid),
            );
        }
        painter.rect_stroke(
            rect,
            theme::DISPLAY_RADIUS,
            Stroke::new(scale, theme::DISPLAY_BORDER),
            StrokeKind::Inside,
        );
        let display = Self {
            painter,
            rect,
            scale,
            caption_size,
            device,
        };
        display.caption(
            rect.left_top(),
            egui::vec2(11.0, 14.0),
            Align2::LEFT_CENTER,
            title,
        );
        display
    }

    pub(in crate::presentation) fn plot(&self) -> Rect {
        self.rect.shrink2(egui::vec2(10.0, 26.0) * self.scale)
    }

    pub(in crate::presentation) fn trace(&self, points: Vec<Pos2>) {
        let color = self.device.accent;
        self.painter.add(egui::Shape::line(
            points.clone(),
            Stroke::new(6.0 * self.scale, color.gamma_multiply(0.20)),
        ));
        self.painter.add(egui::Shape::line(
            points,
            Stroke::new(1.8 * self.scale, color),
        ));
    }

    pub(in crate::presentation) fn center_line(&self) {
        let plot = self.plot();
        self.painter.line_segment(
            [plot.left_center(), plot.right_center()],
            Stroke::new(self.scale, self.device.screen_grid),
        );
    }

    pub(in crate::presentation) fn marker(&self, x: f32) {
        let plot = self.plot();
        self.painter.line_segment(
            [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
            Stroke::new(self.scale, self.device.accent.gamma_multiply(0.5)),
        );
    }

    pub(in crate::presentation) fn point(&self, position: Pos2) {
        self.painter
            .circle_filled(position, 3.0 * self.scale, self.device.accent);
    }

    pub(in crate::presentation) fn footer(&self, left: &str, right: &str) {
        if !left.is_empty() {
            self.caption(
                self.rect.left_bottom(),
                egui::vec2(11.0, -13.0),
                Align2::LEFT_CENTER,
                left,
            );
        }
        if !right.is_empty() {
            self.caption(
                self.rect.right_bottom(),
                egui::vec2(-12.0, -13.0),
                Align2::RIGHT_CENTER,
                right,
            );
        }
    }

    fn caption(&self, corner: Pos2, offset: egui::Vec2, align: Align2, label: &str) {
        self.painter.text(
            corner + offset * self.scale,
            align,
            label,
            FontId::monospace(self.caption_size),
            self.device.accent.lerp_to_gamma(theme::TEXT, 0.32),
        );
    }
}
