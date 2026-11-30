use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke, StrokeKind};

use super::module_card::enclosure;

use crate::presentation::theme::{self, DeviceTheme, Hardware};

pub(in crate::presentation) const FACE_INSET: f32 = 5.0;
pub(in crate::presentation) const PANEL_TOP: f32 = FACE_INSET + 52.0;

pub(in crate::presentation) fn paint(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    device: &DeviceTheme,
    selected: bool,
) {
    let radius = theme::CARD_RADIUS;
    let border = Stroke::new(1.0, device.shell_edge);
    let frame = enclosure(device.shell, border).shadow(theme::CARD_SHADOW);
    painter.add(frame.paint(rect.shrink(border.width)));
    let face = rect.shrink(FACE_INSET * scale);
    let seam = rect.top() + PANEL_TOP * scale;
    let header = Rect::from_min_max(face.min, egui::pos2(face.right(), seam));
    let panel = Rect::from_min_max(egui::pos2(face.left(), seam), face.max);
    gradient(painter, header, device.header);
    gradient(painter, panel, device.plate);
    painter.line_segment(
        [panel.left_top(), panel.right_top()],
        Stroke::new(1.5 * scale, Color32::BLACK),
    );
    painter.rect_stroke(
        face,
        0,
        Stroke::new(scale, device.shell_edge),
        StrokeKind::Inside,
    );
    let outline = if selected {
        device.accent
    } else {
        device.shell_edge
    };
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(if selected { 2.0 } else { 1.0 }, outline),
        StrokeKind::Inside,
    );
    fittings(painter, header, scale, device);
}

fn gradient(painter: &Painter, rect: Rect, colors: [Color32; 2]) {
    let mut mesh = egui::Mesh::default();
    for (pos, color) in [
        (rect.left_top(), colors[0]),
        (rect.right_top(), colors[0]),
        (rect.right_bottom(), colors[1]),
        (rect.left_bottom(), colors[1]),
    ] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

fn fittings(painter: &Painter, header: Rect, scale: f32, device: &DeviceTheme) {
    let x = header.right() - 16.0 * scale;
    let center = egui::pos2(x, header.top() + 15.0 * scale);
    painter.circle_filled(center, 5.5 * scale, device.plate[1]);
    painter.circle_filled(center, 2.7 * scale, device.accent);
    let lower = egui::pos2(x, header.bottom() - 13.0 * scale);
    match device.hardware {
        Hardware::SlottedScrews => {
            painter.circle_filled(lower, 6.0 * scale, device.shell);
            painter.circle_stroke(lower, 5.2 * scale, Stroke::new(scale, device.shell_edge));
            let half = egui::vec2(2.8, 2.8) * scale;
            painter.line_segment(
                [lower - half, lower + half],
                Stroke::new(1.5 * scale, device.plate[1]),
            );
        }
        Hardware::HexBolts => {
            let corners: Vec<Pos2> = (0_u16..6)
                .map(|index| {
                    let angle = f32::from(index) * std::f32::consts::TAU / 6.0;
                    lower + egui::vec2(angle.cos(), angle.sin()) * (7.0 * scale)
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(
                corners,
                device.shell,
                Stroke::new(scale, device.shell_edge),
            ));
            painter.circle_filled(lower, 2.5 * scale, device.plate[1]);
        }
        Hardware::VentSlots => {
            for offset in [-8.0, 0.0, 8.0] {
                let slot = Rect::from_center_size(
                    lower + egui::vec2(offset * scale, 0.0),
                    egui::vec2(3.0, 10.0) * scale,
                );
                painter.rect_filled(slot, 1, device.plate[1]);
            }
        }
    }
}
