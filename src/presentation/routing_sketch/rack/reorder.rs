use eframe::egui::{self, Color32, CursorIcon, DragAndDrop, Rect, Response};

use super::super::rack_panel::GAP;

#[derive(Clone, Copy)]
pub(super) struct DeviceDrag(pub(super) usize);

impl DeviceDrag {
    pub(super) fn attach(self, handle: &Response) {
        handle.dnd_set_drag_payload(self);
        if handle.hovered() {
            handle.ctx.set_cursor_icon(CursorIcon::Grab);
        }
    }
}

pub(super) fn show_drop_target(
    ui: &egui::Ui,
    headers: &[(usize, Rect)],
    end_y: f32,
    color: Color32,
) -> Option<(usize, usize)> {
    let payload = DragAndDrop::payload::<DeviceDrag>(ui.ctx())?;
    let source = headers.iter().position(|(id, _)| *id == payload.0)?;
    let (pointer, released, dt) = ui.input(|input| {
        (
            input.pointer.interact_pos(),
            input.pointer.button_released(egui::PointerButton::Primary),
            input.stable_dt,
        )
    });
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    let clip = ui.clip_rect();
    if clip.height() < 2.0 {
        return None;
    }
    let pointer = pointer.filter(|&position| clip.contains(position))?;
    if !released {
        scroll_at_edge(ui, clip, pointer.y, dt);
    }
    let slot = headers.partition_point(|(_, header)| header.center().y <= pointer.y);
    if slot == source || slot == source + 1 {
        return None;
    }
    let y = headers.get(slot).map_or(end_y, |(_, header)| header.top()) - GAP / 2.0;
    let y = y.clamp(clip.top() + 1.0, clip.bottom() - 1.0);
    ui.painter()
        .hline(clip.x_range(), y, egui::Stroke::new(3.0, color));
    if released {
        DragAndDrop::clear_payload(ui.ctx());
        return Some((payload.0, slot));
    }
    None
}

fn scroll_at_edge(ui: &egui::Ui, clip: Rect, y: f32, dt: f32) {
    const EDGE: f32 = 30.0;
    const SPEED: f32 = 650.0;
    let top = (EDGE - (y - clip.top())).max(0.0);
    let bottom = (EDGE - (clip.bottom() - y)).max(0.0);
    let delta = (top - bottom) / EDGE * SPEED * dt.min(0.04);
    if delta != 0.0 {
        ui.scroll_with_delta_animation(
            egui::vec2(0.0, delta),
            egui::style::ScrollAnimation::none(),
        );
        ui.ctx().request_repaint();
    }
}
