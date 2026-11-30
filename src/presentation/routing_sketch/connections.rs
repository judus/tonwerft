//! Cable gestures, socket feedback and endpoint picking for the routing canvas.

use super::model::{Diagram, NewPort, SocketId, cable_curve};
use crate::presentation::{components::button, theme};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};

#[derive(Clone, Copy)]
pub(super) struct Socket {
    pub(super) id: SocketId,
    pub(super) center: Pos2,
    pub(super) knob: bool,
}

impl Socket {
    fn hit_rect(self, zoom: f32) -> Rect {
        Rect::from_center_size(self.center, Vec2::splat((18.0 * zoom).clamp(12.0, 22.0)))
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
    picker: Option<Socket>,
}

impl Connections {
    pub(super) fn active(&self) -> bool {
        self.drag.is_some() || self.picker.is_some()
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        zoom: f32,
        sockets: &[Socket],
        card_rects: &[Rect],
        diagram: &mut Diagram,
    ) -> Option<SpawnRequest> {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.drag = None;
            self.picker = None;
            return None;
        }
        let clip = ui.clip_rect();
        let cursor = ui.input(|input| input.pointer.interact_pos());
        let hovered = cursor
            .filter(|&pos| clip.contains(pos))
            .and_then(|pos| Self::under_pointer(sockets, zoom, pos));
        for &socket in sockets {
            let response = ui.interact(
                socket.hit_rect(zoom),
                ui.scope_id().with(("cable-socket", socket.id, socket.knob)),
                Sense::click_and_drag(),
            );
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.drag = Some(socket);
                self.picker = None;
            }
            if response.drag_stopped_by(egui::PointerButton::Primary)
                && let Some(origin) = self.drag.take()
                && let Some(pos) = cursor.filter(|&pos| clip.contains(pos))
            {
                if let Some(target) = hovered {
                    diagram.connect(origin.id, target.id);
                } else if !card_rects.iter().any(|rect| rect.contains(pos)) {
                    self.picker = Some(Socket {
                        center: pos,
                        ..origin
                    });
                }
            }
            if response.clicked() {
                self.picker = Some(socket);
            }
            response
                .on_hover_cursor(egui::CursorIcon::Crosshair)
                .on_hover_text(format!(
                    "{}\nDrag to connect or click to pick",
                    diagram.socket_name(socket.id)
                ));
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.drag = None;
        }
        Self::paint(painter, zoom, sockets, diagram, self.drag, hovered, cursor);
        self.show_picker(ui, diagram)
    }

    fn under_pointer(sockets: &[Socket], zoom: f32, pos: Pos2) -> Option<Socket> {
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

    fn paint(
        painter: &egui::Painter,
        zoom: f32,
        sockets: &[Socket],
        diagram: &Diagram,
        drag: Option<Socket>,
        hovered: Option<Socket>,
        cursor: Option<Pos2>,
    ) {
        if let (Some(origin), Some(pos)) = (drag, cursor) {
            let end = hovered
                .filter(|target| diagram.compatible(origin.id, target.id))
                .map_or(pos, |target| target.center);
            let points = if origin.id.output {
                cable_curve(origin.center, end)
            } else {
                cable_curve(end, origin.center)
            };
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                points,
                false,
                Color32::TRANSPARENT,
                Stroke::new(2.5, diagram.socket_color(origin.id)),
            ));
        }
        for socket in sockets {
            let linked = if socket.id.output {
                diagram
                    .graph
                    .cables
                    .iter()
                    .any(|cable| cable.source == socket.id.endpoint)
            } else {
                diagram.incoming(socket.id.endpoint).is_some()
            };
            let compatible = drag.is_some_and(|origin| diagram.compatible(origin.id, socket.id));
            let is_hovered =
                hovered.is_some_and(|other| other.id == socket.id && other.knob == socket.knob);
            let color = diagram.socket_color(socket.id);
            let radius = (5.0 * zoom).clamp(3.5, 7.0);
            if compatible || is_hovered {
                painter.circle_stroke(socket.center, radius + 2.7, Stroke::new(1.2, color));
            }
            let ring = if drag.is_some() && !compatible && !is_hovered {
                color.gamma_multiply(0.55)
            } else {
                color
            };
            painter.circle_filled(socket.center, radius, theme::CANVAS);
            painter.circle_stroke(socket.center, radius - 0.6, Stroke::new(1.25, ring));
            if linked {
                painter.circle_filled(socket.center, radius * 0.4, ring);
            }
        }
    }

    fn show_picker(&mut self, ui: &egui::Ui, diagram: &mut Diagram) -> Option<SpawnRequest> {
        let origin = self.picker?;
        let mut open = true;
        let choice = egui::Popup::new(
            ui.scope_id().with("compatible-ports"),
            ui.ctx().clone(),
            origin.center,
            ui.layer_id(),
        )
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| Self::picker_contents(ui, diagram, origin.id))
        .and_then(|response| response.inner);
        if !open || choice.is_some() {
            self.picker = None;
        }
        match choice {
            Some(PickerChoice::Existing(choice)) => {
                diagram.connect(origin.id, choice);
                None
            }
            Some(PickerChoice::New(port)) => Some(SpawnRequest {
                origin: origin.id,
                port,
                at: origin.center,
            }),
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
