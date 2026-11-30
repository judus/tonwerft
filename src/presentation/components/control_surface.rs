//! Themed placement and drawing context for shared module controls.

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText};

use crate::{
    instrument::controls::Parameter,
    presentation::{
        midi_learn,
        theme::{self, DeviceTheme},
    },
};

use super::{
    Display, PanelSlots, button, button::place_button, control_button, display::BEZEL_WIDTH,
    knob::OUTER_RADIUS,
};

#[derive(Clone, Copy)]
pub(in crate::presentation) enum ControlDensity {
    Standard,
    Compact,
}

impl ControlDensity {
    pub(super) const READOUT_HEIGHT: f32 = 20.0;

    pub(in crate::presentation) const fn knob_center_y(self) -> f32 {
        match self {
            Self::Standard => 39.0,
            Self::Compact => 39.0 + Self::READOUT_HEIGHT + 5.0,
        }
    }

    pub(in crate::presentation) const COMPACT_KNOB_HEIGHT: f32 = 122.0;
}

pub(in crate::presentation) struct ControlSurface<'a> {
    pub(in crate::presentation) painter: &'a egui::Painter,
    pub(in crate::presentation) rect: Rect,
    pub(in crate::presentation) scale: f32,
    pub(in crate::presentation) device: &'a DeviceTheme,
    pub(in crate::presentation) density: ControlDensity,
}

impl ControlSurface<'_> {
    pub(in crate::presentation) fn area(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_min_size(
            self.rect.min + egui::vec2(x, y) * self.scale,
            egui::vec2(width, height) * self.scale,
        )
    }

    pub(in crate::presentation) fn knob_rect(&self, column: u16) -> Rect {
        self.knob_slot(
            self.knob_row(28.0 + f32::from(column) * 132.0, 120.0),
            column,
            3,
        )
    }

    pub(in crate::presentation) fn knob_row(&self, x: f32, width: f32) -> Rect {
        self.area(x, 253.0, width, 112.0)
    }

    pub(in crate::presentation) fn knob_slot(&self, card: Rect, column: u16, count: u16) -> Rect {
        match self.density {
            ControlDensity::Standard => card,
            ControlDensity::Compact => {
                let slot_width = self.rect.width() / f32::from(count);
                let center = self.rect.left() + (f32::from(column) + 0.5) * slot_width;
                let half_hit_width = (slot_width * 0.5).min(OUTER_RADIUS * self.scale);
                let slots = PanelSlots::new(self.rect);
                let content = slots.control_content(slots.primary());
                Rect::from_center_size(
                    egui::pos2(center, content.center().y),
                    egui::vec2(
                        2.0 * half_hit_width,
                        ControlDensity::COMPACT_KNOB_HEIGHT * self.scale,
                    ),
                )
            }
        }
    }

    pub(in crate::presentation) fn choice_slot(&self, card: Rect, column: u16, count: u16) -> Rect {
        match self.density {
            ControlDensity::Standard => card,
            ControlDensity::Compact => {
                let slots = PanelSlots::new(self.rect);
                slots.button(slots.top_controls(), column, count)
            }
        }
    }

    pub(in crate::presentation) fn secondary_choice_slot(
        &self,
        card: Rect,
        column: u16,
        count: u16,
    ) -> Rect {
        match self.density {
            ControlDensity::Standard => card,
            ControlDensity::Compact => {
                let slots = PanelSlots::new(self.rect);
                slots.button(slots.bottom_controls(), column, count)
            }
        }
    }

    pub(in crate::presentation) fn font_size(&self, nominal: f32, compact_minimum: f32) -> f32 {
        let size = nominal * self.scale;
        match self.density {
            ControlDensity::Standard => size,
            ControlDensity::Compact => size.max(compact_minimum),
        }
    }

    pub(in crate::presentation) const fn knob_label_color(&self) -> Color32 {
        match self.density {
            ControlDensity::Standard => theme::MUTED,
            ControlDensity::Compact => theme::TEXT,
        }
    }

    pub(in crate::presentation) fn text(
        &self,
        x: f32,
        y: f32,
        text: &str,
        size: f32,
        color: Color32,
        align: Align2,
    ) {
        self.painter.text(
            self.rect.min + egui::vec2(x, y) * self.scale,
            align,
            text,
            FontId::monospace(self.font_size(size, 9.0).max(8.0)),
            color,
        );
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
        let response = place_button(ui, rect, self.scale, choice);
        midi_learn::attach(ui, &response, parameter);
        response.clicked()
    }

    pub(in crate::presentation) fn display(&self, title: &str) -> Display<'_> {
        let bezel_width = BEZEL_WIDTH * self.scale;
        let (screen, bezel) = match self.density {
            ControlDensity::Standard => (
                self.area(18.0, 111.0, self.rect.width() / self.scale - 36.0, 136.0),
                egui::Vec2::splat(bezel_width),
            ),
            ControlDensity::Compact => {
                let bezel = egui::vec2(0.0, bezel_width);
                (PanelSlots::new(self.rect).upper().shrink2(bezel), bezel)
            }
        };
        Display::new(
            self.painter,
            screen,
            bezel,
            self.scale,
            self.font_size(9.0, 8.0),
            self.device,
            title,
        )
    }

    pub(in crate::presentation) fn assignment(&self, ui: &mut egui::Ui, label: &str) -> bool {
        let label = RichText::new(label)
            .monospace()
            .size(10.0 * self.scale)
            .color(theme::MODULATION);
        let select = RichText::new("Select cable")
            .monospace()
            .size(9.0 * self.scale)
            .color(theme::MUTED);
        let assignment = button(label).right_text(select);
        place_button(
            ui,
            self.area(18.0, 373.0, self.rect.width() / self.scale - 36.0, 23.0),
            self.scale,
            assignment,
        )
        .on_hover_text("Select this cable to see its amount in the toolbar")
        .clicked()
    }
}
