//! Common rack housing for instruments and docked devices.

use eframe::egui::{self, Color32, PointerButton, Rect, Sense, Stroke, StrokeKind};

use super::{FACEPLATE_INSET, GAP, GAP_POINTS, instrument_tray};
use crate::presentation::{
    components::panel_material,
    theme::{self, Finish},
};

const RAIL_WIDTH: i8 = 22;
const HEADER_HEIGHT: f32 = 42.0;
const FOOTER_HEIGHT: i8 = 6;
const BAR_TINT_MIX: f32 = 0.45;

pub(in crate::presentation::routing_sketch) struct RackFrame {
    bar_color: Color32,
    tray_color: Color32,
}

pub(in crate::presentation::routing_sketch) struct Header<Controls> {
    pub(in crate::presentation::routing_sketch) response: egui::Response,
    pub(in crate::presentation::routing_sketch) title_bounds: Rect,
    pub(in crate::presentation::routing_sketch) controls: Controls,
}

impl RackFrame {
    pub(in crate::presentation::routing_sketch) const RAILS_WIDTH: f32 = 2.0 * RAIL_WIDTH as f32;
    pub(in crate::presentation::routing_sketch) const HEADER_BUTTON: f32 = 28.0;
    pub(in crate::presentation::routing_sketch) const DOCK_OVERHEAD: f32 =
        HEADER_HEIGHT + FOOTER_HEIGHT as f32 + GAP;

    pub(in crate::presentation::routing_sketch) fn new(
        finish: Finish,
        tint: Option<[u8; 3]>,
    ) -> Self {
        let plate = finish.device().plate[0];
        Self {
            bar_color: tint.map_or(plate, |[red, green, blue]| {
                plate.lerp_to_gamma(Color32::from_rgb(red, green, blue), BAR_TINT_MIX)
            }),
            tray_color: instrument_tray(finish),
        }
    }

    pub(in crate::presentation::routing_sketch) fn dock(id: &'static str) -> egui::Panel {
        egui::Panel::bottom(id)
            .show_separator_line(false)
            .frame(egui::Frame::new().outer_margin(egui::Margin {
                top: GAP_POINTS,
                ..egui::Margin::ZERO
            }))
    }

    pub(in crate::presentation::routing_sketch) fn show_collapsible<Content>(
        &self,
        ui: &mut egui::Ui,
        name: &str,
        collapsed: &mut bool,
        add_content: impl FnOnce(&mut egui::Ui) -> Content,
    ) -> Option<Content> {
        let (header, content) = self.show(
            ui,
            name,
            *collapsed,
            |_| (),
            |ui| (!*collapsed).then(|| add_content(ui)),
        );
        let verb = if *collapsed { "expand" } else { "collapse" };
        let title = ui
            .interact(
                header.response.rect,
                ui.scope_id().with("rack-dock-title"),
                Sense::click(),
            )
            .accessible_name(format!("{name} header"))
            .on_hover_text(format!("Double-click to {verb}"));
        if title.double_clicked_by(PointerButton::Primary) {
            *collapsed = !*collapsed;
            ui.ctx().request_repaint();
        }
        content
    }

    pub(in crate::presentation::routing_sketch) fn show<Controls, Content>(
        &self,
        ui: &mut egui::Ui,
        name: &str,
        collapsed: bool,
        add_controls: impl FnOnce(&mut egui::Ui) -> Controls,
        add_content: impl FnOnce(&mut egui::Ui) -> Content,
    ) -> (Header<Controls>, Content) {
        let frame = egui::Frame::new()
            .fill(theme::PANEL)
            .inner_margin(egui::Margin {
                left: RAIL_WIDTH,
                right: RAIL_WIDTH,
                top: 0,
                bottom: FOOTER_HEIGHT,
            })
            .show(ui, |ui| {
                let spacing = ui.spacing().item_spacing.y;
                ui.spacing_mut().item_spacing.y = 0.0;
                let header = self.header(ui, name, add_controls);
                ui.spacing_mut().item_spacing.y = spacing;
                (header, add_content(ui))
            });
        let bounds = frame.response.rect;
        let painter = ui.painter();
        let mut lip_bounds = bounds.shrink2(egui::vec2(f32::from(RAIL_WIDTH), 0.0));
        lip_bounds.set_top(bounds.bottom() - f32::from(FOOTER_HEIGHT));
        let lip = self.paint_bar_gaps(painter, lip_bounds);
        panel_material::paint(painter, lip, self.bar_color);
        if collapsed {
            painter.hline(
                lip.x_range(),
                lip.top(),
                theme::panel_divider(self.bar_color),
            );
        }
        painter.rect_stroke(bounds, 0, Stroke::new(1.0, theme::EDGE), StrokeKind::Inside);
        mounting_holes(
            painter,
            bounds,
            lip.x_range(),
            frame.inner.0.response.rect.center().y,
            collapsed,
        );
        frame.inner
    }

    fn paint_bar_gaps(&self, painter: &egui::Painter, bounds: Rect) -> Rect {
        let face = bounds.shrink2(egui::vec2(FACEPLATE_INSET, 0.0));
        for side in [
            egui::Rangef::new(bounds.left(), face.left()),
            egui::Rangef::new(face.right(), bounds.right()),
        ] {
            painter.rect_filled(
                Rect::from_x_y_ranges(side, bounds.y_range()),
                0,
                self.tray_color,
            );
        }
        face
    }

    fn header<Controls>(
        &self,
        ui: &mut egui::Ui,
        name: &str,
        add_controls: impl FnOnce(&mut egui::Ui) -> Controls,
    ) -> Header<Controls> {
        let (bar, painter) = ui.allocate_painter(
            egui::vec2(ui.available_width(), HEADER_HEIGHT),
            Sense::hover(),
        );
        let bar_face = self.paint_bar_gaps(&painter, bar.rect);
        panel_material::paint_header(&painter, bar_face, self.bar_color);
        let mut controls = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("rack-frame-header")
                .max_rect(bar_face.shrink2(egui::vec2(10.0, 0.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        controls.spacing_mut().item_spacing.x = 6.0;
        controls.spacing_mut().interact_size.y = Self::HEADER_BUTTON;
        controls.spacing_mut().button_padding = egui::vec2(6.0, 4.0);
        let result = add_controls(&mut controls);
        let title = controls.available_rect_before_wrap();
        paint_title(
            &painter,
            name,
            Rect::from_x_y_ranges(title.x_range(), bar_face.y_range()),
        );
        Header {
            response: bar,
            title_bounds: Rect::from_min_max(
                bar_face.min,
                egui::pos2(title.right(), bar_face.bottom()),
            ),
            controls: result,
        }
    }
}

pub(in crate::presentation::routing_sketch) fn paint_title(
    painter: &egui::Painter,
    name: &str,
    bounds: Rect,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_uppercase(),
        theme::instrument_title_font(),
        Color32::WHITE,
    );
    job.wrap.max_width = bounds.width().max(0.0);
    job.wrap.max_rows = 1;
    let label = painter.layout_job(job);
    let text_center = if label.mesh_bounds.is_finite() {
        label.mesh_bounds.center().y
    } else {
        label.rect.center().y
    };
    painter.galley(
        egui::pos2(bounds.left(), bounds.center().y - text_center),
        label,
        Color32::WHITE,
    );
}

fn mounting_holes(
    painter: &egui::Painter,
    bounds: Rect,
    face: egui::Rangef,
    top: f32,
    collapsed: bool,
) {
    let rings = Stroke::new(1.0, theme::MUTED.gamma_multiply(0.72));
    for x in [
        f32::midpoint(bounds.left(), face.min),
        f32::midpoint(bounds.right(), face.max),
    ] {
        painter.circle(egui::pos2(x, top), 2.7, theme::WORKSPACE, rings);
        if !collapsed {
            painter.circle(
                egui::pos2(x, bounds.bottom() - 12.0),
                2.7,
                theme::WORKSPACE,
                rings,
            );
        }
    }
}
