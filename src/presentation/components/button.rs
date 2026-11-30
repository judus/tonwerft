use eframe::egui::{Button, IntoAtoms, Rect, Response, RichText, Ui};

use crate::presentation::theme;

pub(in crate::presentation) fn button<'a>(label: impl IntoAtoms<'a>) -> Button<'a> {
    Button::new(label)
        .stroke(theme::BUTTON_BORDER)
        .corner_radius(theme::BUTTON_RADIUS)
}

pub(in crate::presentation) fn control_button(label: &str, font_size: f32) -> Button<'_> {
    button(RichText::new(label).monospace().size(font_size))
}

/// Places the same native button in a zoomed canvas without advancing its layout.
pub(super) fn place_button(ui: &mut Ui, rect: Rect, scale: f32, widget: Button<'_>) -> Response {
    ui.place(rect, |ui: &mut Ui| {
        ui.spacing_mut().button_padding *= scale;
        ui.add(widget.small().truncate())
    })
}
