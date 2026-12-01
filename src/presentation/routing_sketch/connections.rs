//! Cable gestures, socket feedback and endpoint picking for the routing canvas.

use super::{
    canvas_geometry::{CableEnd, CanvasGeometry},
    model::{Diagram, NewPort, SocketId},
};
use crate::presentation::{components::button, theme};
use eframe::egui::{self, Pos2, Rect, Sense, Stroke, Vec2};

#[derive(Clone, Copy)]
pub(super) struct Socket {
    pub(super) id: SocketId,
    pub(super) center: Pos2,
    pub(super) plate_edge: Pos2,
}

impl Socket {
    pub(super) fn jack_center(edge: Pos2, output: bool, zoom: f32) -> Pos2 {
        let inset = if output { -15.0 } else { 15.0 };
        edge + egui::vec2(inset * zoom, 0.0)
    }

    fn hit_rect(self, zoom: f32) -> Rect {
        Rect::from_center_size(self.center, Vec2::splat((18.0 * zoom).clamp(12.0, 22.0)))
    }

    fn widget_id(self, ui: &egui::Ui) -> egui::Id {
        ui.scope_id().with(("cable-socket", self.id))
    }

    pub(super) fn under_pointer(sockets: &[Self], zoom: f32, pos: Pos2) -> Option<Self> {
        sockets
            .iter()
            .copied()
            .filter(|socket| socket.hit_rect(zoom).contains(pos))
            .min_by(|a, b| {
                a.center
                    .distance_sq(pos)
                    .total_cmp(&b.center.distance_sq(pos))
            })
    }
}

pub(super) struct SpawnRequest {
    pub(super) origin: SocketId,
    pub(super) port: NewPort,
    pub(super) at: Pos2,
}

enum PickerChoice {
    Existing(SocketId),
    New(NewPort),
}

#[derive(Default)]
pub(super) struct Connections {
    drag: Option<Socket>,
    picker: Option<(SocketId, Pos2)>,
}

impl Connections {
    pub(super) fn active(&self) -> bool {
        self.drag.is_some() || self.picker.is_some()
    }

    pub(super) fn update(
        &mut self,
        ui: &egui::Ui,
        sockets: &[Vec<Socket>],
        hovered: Option<Socket>,
        cursor: Option<Pos2>,
        over_card: bool,
        diagram: &mut Diagram,
    ) {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.drag = None;
            self.picker = None;
            return;
        }
        for &socket in sockets.iter().flatten() {
            let Some(response) = ui.ctx().read_response(socket.widget_id(ui)) else {
                continue;
            };
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.drag = Some(socket);
                self.picker = None;
            }
            if response.drag_stopped_by(egui::PointerButton::Primary)
                && let Some(origin) = self.drag.take()
                && let Some(pos) = cursor
            {
                if let Some(target) = hovered {
                    diagram.connect(origin.id, target.id);
                } else if !over_card {
                    self.picker = Some((origin.id, pos));
                }
            }
            if response.clicked() {
                self.picker = Some((socket.id, socket.center));
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.drag = None;
        }
    }

    pub(super) fn paint_drag(
        &self,
        painter: &egui::Painter,
        geometry: CanvasGeometry,
        card_bounds: impl Fn(usize) -> Rect,
        cursor: Pos2,
        hovered: Option<Socket>,
        diagram: &Diagram,
    ) {
        let Some(origin) = self.drag else { return };
        let target = hovered.filter(|target| diagram.compatible(origin.id, target.id));
        let attached = |socket: Socket| CableEnd {
            anchor: socket.plate_edge,
            card: card_bounds(socket.id.endpoint.node),
        };
        let free = CableEnd {
            anchor: cursor,
            card: Rect::from_min_max(cursor, cursor),
        };
        let origin_end = attached(origin);
        let target_end = target.map_or(free, attached);
        let (start, end) = if origin.id.output {
            (origin_end, target_end)
        } else {
            (target_end, origin_end)
        };
        geometry
            .cable(start, end)
            .paint(painter, drag_stroke(diagram, origin));
    }

    pub(super) fn show_sockets(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        zoom: f32,
        sockets: &[Socket],
        diagram: &Diagram,
        hovered: Option<Socket>,
    ) {
        for &socket in sockets {
            ui.interact(
                socket.hit_rect(zoom).intersect(painter.clip_rect()),
                socket.widget_id(ui),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::Crosshair)
            .on_hover_text(format!(
                "{}\nDrag to connect or click to pick",
                diagram.socket_name(socket.id)
            ));
            let linked = if socket.id.output {
                diagram
                    .graph
                    .cables
                    .iter()
                    .any(|cable| cable.source == socket.id.endpoint)
            } else {
                diagram.incoming(socket.id.endpoint).is_some()
            };
            let compatible = self
                .drag
                .is_some_and(|origin| diagram.compatible(origin.id, socket.id));
            let is_hovered = hovered.is_some_and(|other| other.id == socket.id);
            let color = diagram.socket_color(socket.id);
            let radius = (5.5 * zoom).min(7.0);
            let ring_width = (radius * 0.35).min(1.25);
            if compatible || is_hovered {
                painter.circle_stroke(socket.center, radius + 2.7, Stroke::new(1.2, color));
            }
            if let Some(origin) = self.drag
                && (origin.id == socket.id || (compatible && is_hovered))
            {
                painter.line_segment(
                    [socket.plate_edge, socket.center],
                    drag_stroke(diagram, origin),
                );
            }
            let ring = if self.drag.is_some() && !compatible && !is_hovered {
                color.gamma_multiply(0.55)
            } else {
                color
            };
            painter.circle_filled(socket.center, radius, theme::CANVAS);
            painter.circle_stroke(
                socket.center,
                radius - ring_width * 0.5,
                Stroke::new(ring_width, ring),
            );
            if linked {
                painter.circle_filled(socket.center, radius * 0.4, ring);
            }
        }
    }

    pub(super) fn show_picker(
        &mut self,
        ui: &egui::Ui,
        diagram: &mut Diagram,
    ) -> Option<SpawnRequest> {
        let (origin, at) = self.picker?;
        let mut open = true;
        let choice = egui::Popup::new(
            ui.scope_id().with("compatible-ports"),
            ui.ctx().clone(),
            at,
            ui.layer_id(),
        )
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| Self::picker_contents(ui, diagram, origin))
        .and_then(|response| response.inner);
        if !open || choice.is_some() {
            self.picker = None;
        }
        match choice {
            Some(PickerChoice::Existing(choice)) => {
                diagram.connect(origin, choice);
                None
            }
            Some(PickerChoice::New(port)) => Some(SpawnRequest { origin, port, at }),
            None => None,
        }
    }

    fn picker_contents(
        ui: &mut egui::Ui,
        diagram: &Diagram,
        origin: SocketId,
    ) -> Option<PickerChoice> {
        ui.strong(if origin.output {
            "Connect to input"
        } else {
            "Choose an output"
        });
        ui.label(diagram.socket_name(origin));
        if !origin.output {
            if diagram.accepts_multiple(origin.endpoint) {
                ui.small("Each source adds a separate modulation cable.");
            } else if diagram.incoming(origin.endpoint).is_some() {
                ui.small("Choosing a different output replaces the current connection.");
            }
        }
        ui.separator();
        let mut existing = diagram
            .socket_ids()
            .filter(|&candidate| diagram.compatible(origin, candidate))
            .peekable();
        let mut new_ports = diagram.compatible_new(origin).peekable();
        if existing.peek().is_none() && new_ports.peek().is_none() {
            ui.label("No compatible ports in this sketch.");
            return None;
        }
        if existing.peek().is_some() {
            ui.label("Existing modules");
            let chosen = egui::ScrollArea::vertical()
                .id_salt("existing-modules")
                .max_height(200.0)
                .show(ui, |ui| {
                    Self::existing_choices(ui, diagram, origin, existing)
                })
                .inner;
            if chosen.is_some() {
                return chosen.map(PickerChoice::Existing);
            }
        }
        if new_ports.peek().is_some() {
            ui.separator();
            ui.label("Create and connect");
            for port in new_ports {
                let module_name = port.kind.display().title;
                let port_name = port.kind.ports(!origin.output)[port.index].label;
                if ui
                    .add(button(format!("New {module_name} · {port_name}")))
                    .clicked()
                {
                    return Some(PickerChoice::New(port));
                }
            }
        }
        None
    }

    fn existing_choices(
        ui: &mut egui::Ui,
        diagram: &Diagram,
        origin: SocketId,
        mut candidates: impl Iterator<Item = SocketId>,
    ) -> Option<SocketId> {
        candidates.find(|&candidate| {
            let (source, target) = if candidate.output {
                (candidate.endpoint, origin.endpoint)
            } else {
                (origin.endpoint, candidate.endpoint)
            };
            let connected = diagram.connection(source, target).is_some();
            ui.add(button(diagram.socket_name(candidate)).selected(connected))
                .clicked()
        })
    }
}

fn drag_stroke(diagram: &Diagram, origin: Socket) -> Stroke {
    Stroke::new(2.5, diagram.socket_color(origin.id))
}
