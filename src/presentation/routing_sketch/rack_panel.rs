//! Shared surfaces for the instrument rack and its performance controls.

mod frame;

use eframe::egui::{self, Color32, FontId, Rect};

use crate::presentation::{
    components::panel_material,
    theme::{self, DeviceTheme, Finish},
};

pub(super) use crate::presentation::components::panel_face as face;
pub(super) use frame::{RackFrame, paint_title};

const GAP_POINTS: i8 = 5;
pub(super) const GAP: f32 = GAP_POINTS as f32;
pub(super) const FACEPLATE_INSET: f32 = GAP;
const HEADER: f32 = 24.0;
const PADDING: f32 = 7.0;

pub(super) fn tray(device: &DeviceTheme) -> Color32 {
    device.plate[1].lerp_to_gamma(Color32::BLACK, 0.65)
}

pub(super) fn instrument_tray(finish: Finish) -> Color32 {
    let brightness = egui::Rgba::from(tray(finish.device())).intensity();
    egui::Rgba::from_gray(brightness).into()
}

pub(super) fn paint(
    painter: &egui::Painter,
    bounds: Rect,
    device: &DeviceTheme,
    title: &str,
) -> Rect {
    let header = Rect::from_min_size(bounds.min, egui::vec2(bounds.width(), HEADER));
    let contents = paint_body(
        painter,
        Rect::from_min_max(header.left_bottom(), bounds.max),
        device,
    );
    panel_material::paint(
        painter,
        header,
        device.plate[0].lerp_to_gamma(device.accent, 0.12),
    );
    let mut label = egui::text::LayoutJob::simple_singleline(
        title.to_owned(),
        FontId::monospace(12.0),
        theme::TEXT,
    );
    label.wrap.max_width = (header.width() - 2.0 * PADDING).max(0.0);
    label.wrap.max_rows = 1;
    let label = painter.layout_job(label);
    painter.galley(
        header.left_center() + egui::vec2(PADDING, -label.size().y * 0.5),
        label,
        theme::TEXT,
    );
    contents
}

pub(super) fn paint_body(painter: &egui::Painter, bounds: Rect, device: &DeviceTheme) -> Rect {
    panel_material::paint(painter, bounds, face(device));
    bounds.shrink(PADDING)
}

pub(super) fn style_faders(ui: &mut egui::Ui, device: &DeviceTheme) {
    let inactive = &mut ui.visuals_mut().widgets.inactive;
    inactive.bg_fill = device.knob;
    inactive.fg_stroke.color = device.accent;
}
