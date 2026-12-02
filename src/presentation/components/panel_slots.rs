//! The shared faceplate geometry for instrument modules and mixer strips.

use eframe::egui::{self, Color32, FontId, Painter, Rect};

use super::panel_material;
use crate::presentation::theme::{self, DeviceTheme};

#[derive(Clone, Copy)]
pub(in crate::presentation) enum PanelBody {
    SplitAtKnobs,
    Continuous,
}

#[derive(Clone, Copy)]
pub(in crate::presentation) struct PanelSlots {
    bounds: Rect,
    zoom: f32,
    primary_only: bool,
}

impl PanelSlots {
    const UNIT: f32 = 24.0;
    const CONTROL_MARGIN_Y: f32 = 5.0;
    const SPACED_ROWS: f32 = 4.0;
    pub(in crate::presentation) const HEIGHT: f32 =
        11.0 * Self::UNIT + 2.0 * Self::SPACED_ROWS * Self::CONTROL_MARGIN_Y;
    pub(in crate::presentation) const CONTROL_SCALE: f32 = 0.76;
    pub(in crate::presentation) const INSET: f32 = 10.0 * Self::CONTROL_SCALE;

    pub(in crate::presentation) const fn new(bounds: Rect) -> Self {
        Self::zoomed(bounds, 1.0)
    }

    pub(in crate::presentation) const fn zoomed(bounds: Rect, zoom: f32) -> Self {
        Self {
            bounds,
            zoom,
            primary_only: false,
        }
    }

    pub(in crate::presentation) const fn knob_row(bounds: Rect) -> Self {
        Self {
            bounds,
            zoom: 1.0,
            primary_only: true,
        }
    }

    pub(in crate::presentation) const fn zoom(self) -> f32 {
        self.zoom
    }

    pub(in crate::presentation) const fn bounds(self) -> Rect {
        self.bounds
    }

    pub(in crate::presentation) fn header(self) -> Rect {
        self.band(self.bounds.top(), self.bounds.top() + self.strip_height())
    }

    pub(in crate::presentation) fn top_controls(self) -> Rect {
        self.band(self.header().bottom(), self.body().top())
    }

    pub(in crate::presentation) fn upper(self) -> Rect {
        let body = self.body();
        self.band(body.top(), body.center().y - self.control_margin())
    }

    pub(in crate::presentation) fn primary(self) -> Rect {
        if self.primary_only {
            return self.bounds;
        }
        self.band(self.upper().bottom(), self.body().bottom())
    }

    pub(in crate::presentation) fn body(self) -> Rect {
        self.band(
            self.bounds.top() + 2.0 * self.strip_height(),
            self.bounds.bottom() - self.strip_height(),
        )
    }

    pub(in crate::presentation) fn bottom_controls(self) -> Rect {
        self.band(self.body().bottom(), self.bounds.bottom())
    }

    pub(in crate::presentation) fn control_content(self, row: Rect) -> Rect {
        row.shrink2(egui::vec2(0.0, self.control_margin()))
    }

    pub(in crate::presentation) fn button(self, row: Rect, column: u16, count: u16) -> Rect {
        let row = self.control_content(row);
        let row = row.shrink2(egui::vec2(
            Self::INSET * self.zoom,
            (row.height() * 0.25).min(2.0 * self.zoom),
        ));
        let gap = 4.0 * Self::CONTROL_SCALE * self.zoom;
        let count = f32::from(count);
        let width = (row.width() - gap * (count - 1.0)) / count;
        let left = row.left() + f32::from(column) * (width + gap);
        Rect::from_min_size(egui::pos2(left, row.top()), egui::vec2(width, row.height()))
    }

    pub(in crate::presentation) fn minimum_width(
        painter: &Painter,
        title: &str,
        controls: f32,
        header_actions: f32,
    ) -> f32 {
        let label = painter.layout_job(Self::title_layout(title, 1.0));
        controls.max((label.size().x + Self::title_insets(header_actions)).ceil())
    }

    pub(in crate::presentation) fn paint(
        self,
        painter: &Painter,
        device: &DeviceTheme,
        title: &str,
        header_actions: f32,
        body: PanelBody,
    ) {
        let face = panel_face(device);
        let header = self.header();
        panel_material::paint(painter, header, face.lerp_to_gamma(Color32::WHITE, 0.025));
        match body {
            PanelBody::SplitAtKnobs => {
                let primary = self.primary();
                let cover = face.lerp_to_gamma(Color32::BLACK, 0.075);
                panel_material::paint(painter, self.top_controls(), cover);
                panel_material::paint(painter, self.upper(), cover);
                panel_material::paint(painter, primary, face);
                panel_material::paint(painter, self.bottom_controls(), cover);
            }
            PanelBody::Continuous => panel_material::paint(
                painter,
                self.band(header.bottom(), self.bounds.bottom()),
                face,
            ),
        }
        let pixel = painter.pixels_per_point().recip();
        let seam = painter.round_to_pixel_center(header.bottom());
        painter.rect_filled(
            self.band(seam - pixel * 0.5, seam + pixel * 0.5),
            0,
            face.lerp_to_gamma(Color32::BLACK, 0.55),
        );
        let mut label = Self::title_layout(title, self.zoom);
        label.wrap.max_width =
            (header.width() - Self::title_insets(header_actions) * self.zoom).max(0.0);
        label.wrap.max_rows = 1;
        let label = painter.layout_job(label);
        painter.galley(
            header.left_center() + egui::vec2(Self::INSET * self.zoom, -label.size().y / 2.0),
            label,
            theme::TEXT,
        );
    }

    fn title_layout(title: &str, zoom: f32) -> egui::text::LayoutJob {
        egui::text::LayoutJob::simple_singleline(
            title.to_owned(),
            FontId::monospace((13.0 * zoom).max(8.0)),
            theme::TEXT,
        )
    }

    fn title_insets(header_actions: f32) -> f32 {
        2.0 * Self::INSET + header_actions
    }

    fn control_margin(self) -> f32 {
        Self::CONTROL_MARGIN_Y * (self.bounds.height() / Self::HEIGHT).min(self.zoom)
    }

    fn strip_height(self) -> f32 {
        let margin = self.control_margin();
        let content_height = self.bounds.height() - 2.0 * Self::SPACED_ROWS * margin;
        // Compress the body first when the mixer has less vertical space.
        (Self::UNIT * self.zoom).min(content_height / 7.0) + 2.0 * margin
    }

    fn band(self, top: f32, bottom: f32) -> Rect {
        Rect::from_min_max(
            egui::pos2(self.bounds.left(), top),
            egui::pos2(self.bounds.right(), bottom),
        )
    }
}

pub(in crate::presentation) fn panel_face(device: &DeviceTheme) -> Color32 {
    device.plate[0].lerp_to_gamma(device.plate[1], 0.25)
}
