//! Rack frame, mounting rails, and header controls for one placed instrument.

use eframe::egui::{self, Color32, Rect, RichText, Sense, Stroke, StrokeKind};

use super::super::rack_panel::{self, FACEPLATE_INSET};
use super::{Device, reorder::DeviceDrag};
use crate::presentation::{
    components::{button, panel_material},
    theme::{self, Finish},
};

const RAIL_WIDTH: i8 = 22;
const HEADER_HEIGHT: f32 = 42.0;
const FOOTER_HEIGHT: i8 = 6;

pub(super) enum Action {
    Select,
    Power,
    ToggleCollapse,
    Edit,
    Remove,
}

#[derive(Clone, Copy)]
pub(super) struct Colors {
    bar_color: Color32,
    tray_color: Color32,
}

impl Colors {
    pub(super) fn new(finish: Finish, tint: Option<[u8; 3]>, selected: bool) -> Self {
        let theme = finish.device().tinted(tint);
        let bar_color = if selected {
            theme.plate[0].lerp_to_gamma(theme.accent, 0.10)
        } else {
            theme.plate[0]
        };
        Self {
            bar_color,
            tray_color: rack_panel::instrument_tray(finish),
        }
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    name: &str,
    device: Device,
    colors: Colors,
    collapsed: bool,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::InnerResponse<Option<Action>> {
    let Colors {
        bar_color,
        tray_color,
    } = colors;
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .inner_margin(egui::Margin {
            left: RAIL_WIDTH,
            right: RAIL_WIDTH,
            top: 0,
            bottom: FOOTER_HEIGHT,
        })
        .show(ui, |ui| {
            let header = header(ui, name, device, collapsed, bar_color, tray_color);
            if !collapsed {
                contents(ui);
            }
            header
        });
    let bounds = frame.response.rect;
    let painter = ui.painter();
    let mut lip_bounds = bounds.shrink2(egui::vec2(f32::from(RAIL_WIDTH), 0.0));
    lip_bounds.set_top(bounds.bottom() - f32::from(FOOTER_HEIGHT));
    let lip = paint_bar_gaps(painter, lip_bounds, tray_color);
    panel_material::paint(painter, lip, bar_color);
    if collapsed {
        painter.hline(lip.x_range(), lip.top(), theme::panel_divider(bar_color));
    }
    painter.rect_stroke(bounds, 0, Stroke::new(1.0, theme::EDGE), StrokeKind::Inside);
    mounting_holes(
        painter,
        bounds,
        lip.x_range(),
        frame.inner.response.rect.center().y,
        collapsed,
    );
    frame.inner
}

fn paint_bar_gaps(painter: &egui::Painter, bounds: Rect, tray_color: Color32) -> Rect {
    let face = bounds.shrink2(egui::vec2(FACEPLATE_INSET, 0.0));
    for side in [
        egui::Rangef::new(bounds.left(), face.left()),
        egui::Rangef::new(face.right(), bounds.right()),
    ] {
        painter.rect_filled(Rect::from_x_y_ranges(side, bounds.y_range()), 0, tray_color);
    }
    face
}

fn header(
    ui: &mut egui::Ui,
    name: &str,
    device: Device,
    collapsed: bool,
    bar_color: Color32,
    tray_color: Color32,
) -> egui::InnerResponse<Option<Action>> {
    let (bar, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width(), HEADER_HEIGHT),
        Sense::hover(),
    );
    let bar_face = paint_bar_gaps(&painter, bar.rect, tray_color);
    panel_material::paint_header(&painter, bar_face, bar_color);
    let mut controls = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("instrument-header")
            .max_rect(bar_face.shrink2(egui::vec2(10.0, 0.0)))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    controls.spacing_mut().item_spacing.x = 6.0;
    controls.spacing_mut().interact_size.y = 26.0;
    controls.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
    let mut action = None;

    let more = controls
        .add(button("…"))
        .accessible_name("Instrument actions")
        .on_hover_text("Instrument actions");
    egui::Popup::menu(&more).show(|ui| {
        if ui.button("Remove from Rack").clicked() {
            action = Some(Action::Remove);
            ui.close();
        }
    });
    if controls
        .add(button("Edit"))
        .accessible_name("Edit instrument")
        .on_hover_text("Edit instrument")
        .clicked()
    {
        action = Some(Action::Edit);
    }

    let (glyph, collapse_label) = if collapsed {
        ("+", "Expand instrument")
    } else {
        ("−", "Collapse instrument")
    };
    if controls
        .add(button(RichText::new(glyph).size(17.0)).min_size(egui::vec2(28.0, 0.0)))
        .accessible_name(collapse_label)
        .on_hover_text(collapse_label)
        .clicked()
    {
        action = Some(Action::ToggleCollapse);
    }

    let (power_label, power_hint) = if device.powered {
        ("Power On", "Turn instrument off")
    } else {
        ("Power Off", "Turn instrument on")
    };
    if controls
        .add(button(power_label).selected(device.powered))
        .accessible_name(power_hint)
        .on_hover_text(power_hint)
        .clicked()
    {
        action = Some(Action::Power);
    }

    let title_rect = controls.available_rect_before_wrap();
    let title = controls
        .interact(
            title_rect,
            controls.scope_id().with("instrument-name"),
            Sense::click_and_drag(),
        )
        .accessible_name(format!("Select {name}"))
        .on_hover_text(format!(
            "{name}\nClick to select for the keyboard. Drag to reorder."
        ));
    DeviceDrag(device.id).attach(&title);
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_uppercase(),
        theme::instrument_title_font(),
        Color32::WHITE,
    );
    job.wrap.max_width = title_rect.width().max(0.0);
    job.wrap.max_rows = 1;
    let label = painter.layout_job(job);
    let text_center = if label.mesh_bounds.is_finite() {
        label.mesh_bounds.center().y
    } else {
        label.rect.center().y
    };
    painter.galley(
        egui::pos2(title_rect.left(), bar_face.center().y - text_center),
        label,
        Color32::WHITE,
    );
    if title.clicked() {
        action = Some(Action::Select);
    }

    egui::InnerResponse::new(action, bar)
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
