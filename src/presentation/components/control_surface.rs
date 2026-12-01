//! Themed placement and drawing context for shared module controls.

use eframe::egui::{self, Pos2, Rect};

use crate::{
    instrument::controls::Parameter,
    presentation::{midi_learn, theme::DeviceTheme},
};

use super::{
    Display, PanelSlots, button::place_button, control_button, display::BEZEL_WIDTH,
    knob::OUTER_RADIUS,
};

pub(in crate::presentation) struct ControlSurface<'a> {
    pub(in crate::presentation) painter: &'a egui::Painter,
    pub(in crate::presentation) slots: PanelSlots,
    pub(in crate::presentation) device: &'a DeviceTheme,
}

impl ControlSurface<'_> {
    const KNOB_HEIGHT: f32 = 122.0;
    const KNOB_CENTER_Y: f32 = 64.0;
    pub(super) const READOUT_HEIGHT: f32 = 20.0;

    pub(in crate::presentation) fn scale(&self) -> f32 {
        let primary = self.slots.control_content(self.slots.primary());
        (primary.height() / Self::KNOB_HEIGHT).min(PanelSlots::CONTROL_SCALE * self.slots.zoom())
    }

    pub(super) fn knob_drag_scale(&self) -> f32 {
        PanelSlots::CONTROL_SCALE * self.slots.zoom()
    }

    pub(in crate::presentation) fn knob_slot(&self, column: u16, count: u16) -> Rect {
        let bounds = self.slots.bounds();
        let slot_width = bounds.width() / f32::from(count);
        let center = bounds.left() + (f32::from(column) + 0.5) * slot_width;
        let scale = self.scale();
        let half_hit_width = (slot_width * 0.5).min(OUTER_RADIUS * scale);
        let primary = self.slots.control_content(self.slots.primary());
        Rect::from_center_size(
            egui::pos2(center, primary.center().y),
            egui::vec2(2.0 * half_hit_width, Self::KNOB_HEIGHT * scale),
        )
    }

    pub(in crate::presentation) fn knob_center(&self, knob: Rect) -> Pos2 {
        knob.center_top() + egui::vec2(0.0, Self::KNOB_CENTER_Y * self.scale())
    }

    pub(in crate::presentation) fn choice_slot(&self, column: u16, count: u16) -> Rect {
        self.slots.button(self.slots.top_controls(), column, count)
    }

    pub(in crate::presentation) fn secondary_choice_slot(&self, column: u16, count: u16) -> Rect {
        self.slots
            .button(self.slots.bottom_controls(), column, count)
    }

    pub(in crate::presentation) fn font_size(&self, nominal: f32, minimum: f32) -> f32 {
        (nominal * self.scale()).max(minimum * self.slots.zoom())
    }

    pub(in crate::presentation) fn choice(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        label: &str,
        selected: bool,
        parameter: Parameter,
    ) -> bool {
        let choice = control_button(label, self.font_size(11.0, 9.0)).selected(selected);
        let response = place_button(ui, rect, self.scale(), choice);
        midi_learn::attach(ui, &response, parameter);
        response.clicked()
    }

    pub(in crate::presentation) fn display(&self, title: &str) -> Display<'_> {
        let bezel = egui::vec2(0.0, BEZEL_WIDTH * self.slots.zoom());
        Display::new(
            self.painter,
            self.slots.upper().shrink2(bezel),
            bezel,
            self.scale(),
            self.font_size(9.0, 8.0),
            self.device,
            title,
        )
    }
}
