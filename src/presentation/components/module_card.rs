use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke};

use crate::presentation::theme;

use super::{ControlSurface, device_shell};

pub(in crate::presentation) fn enclosure(fill: Color32, border: Stroke) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(border)
        .corner_radius(theme::CARD_RADIUS)
}

/// An enclosure at a fixed position on the zoomable canvas.
pub(in crate::presentation) struct ModuleCard<'a> {
    pub(in crate::presentation) controls: ControlSurface<'a>,
}

impl ModuleCard<'_> {
    pub(in crate::presentation) fn header_rect(rect: Rect, scale: f32) -> Rect {
        Rect::from_min_size(rect.min, egui::vec2(rect.width(), 58.0 * scale))
    }

    pub(in crate::presentation) fn paint(&self, title: &str, category: &str, selected: bool) {
        let ControlSurface {
            painter,
            rect,
            scale,
            device,
            ..
        } = self.controls;
        device_shell::paint(painter, rect, scale, device, selected);
        let title = title.to_ascii_uppercase();
        let size = (17.0 * scale).max(9.0);
        let color = device.engraving;
        let mut label = painter.layout_no_wrap(title.clone(), FontId::monospace(size), color);
        let available = rect.width() - 45.0 * scale;
        if label.size().x > available {
            let fit = size * available / label.size().x;
            label = painter.layout_no_wrap(title, FontId::monospace(fit), color);
        }
        let anchor = rect.min + egui::vec2(14.0, 19.0) * scale;
        painter.galley(anchor - egui::vec2(0.0, label.size().y * 0.5), label, color);
        self.controls.text(
            14.0,
            42.0,
            category,
            10.0,
            device.engraving,
            Align2::LEFT_CENTER,
        );
    }
}
