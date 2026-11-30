use super::{
    connections::{Connections, Socket},
    model::{Diagram, EditTarget, ModuleKind, ModuleSettings, NodeView, Selection, SocketId},
    module_controls,
};
use crate::presentation::{
    components::{ControlDensity, ControlSurface, ModuleCard, button},
    theme,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

pub(super) const MIN_ZOOM: f32 = 0.12;
pub(super) const MAX_ZOOM: f32 = 1.5;
const WHEEL_ZOOM_SPEED: f32 = 0.002;

#[derive(Clone, Copy)]
struct EditMenu {
    target: EditTarget,
    position: Pos2,
}

pub(super) struct Canvas {
    pub(super) zoom: f32,
    pan: Vec2,
    center: Pos2,
    last_size: Vec2,
    pub(super) fit_requested: bool,
    pub(super) focus: Option<Rect>,
    pub(super) finish: theme::Finish,
    connections: Connections,
    placement: Option<ModuleKind>,
    edit_menu: Option<EditMenu>,
    marquee_origin: Option<Pos2>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
            center: Pos2::ZERO,
            last_size: Vec2::ZERO,
            fit_requested: true,
            focus: None,
            finish: theme::Finish::default(),
            connections: Connections::default(),
            placement: None,
            edit_menu: None,
            marquee_origin: None,
        }
    }
}

impl Canvas {
    fn point(&self, rect: Rect, world: Pos2) -> Pos2 {
        rect.center() + self.pan + (world - self.center) * self.zoom
    }

    pub(super) fn begin_placement(&mut self, kind: ModuleKind) {
        self.connections = Connections::default();
        self.placement = Some(kind);
        self.edit_menu = None;
        self.marquee_origin = None;
    }

    fn world(&self, rect: Rect, screen: Pos2) -> Pos2 {
        self.center + (screen - rect.center() - self.pan) / self.zoom
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, diagram: &mut Diagram) {
        let (background, painter) = ui.allocate_painter(
            ui.available_size().max(egui::vec2(100.0, 200.0)),
            Sense::click_and_drag(),
        );
        let rect = background.rect;
        painter.rect_filled(rect, 0, theme::CANVAS);
        if self.focus.is_some() || self.fit_requested || self.last_size != rect.size() {
            let bounds = self.focus.take().unwrap_or_else(|| diagram.bounds());
            self.zoom = ((rect.width() - 36.0) / bounds.width())
                .min((rect.height() - 36.0) / bounds.height())
                .clamp(MIN_ZOOM, 1.3);
            self.center = bounds.center();
            self.pan = Vec2::ZERO;
            self.fit_requested = false;
            self.last_size = rect.size();
        }
        let mut canvas_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        canvas_ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        let placing = self.placement.is_some();
        self.navigate(&background, &canvas_ui);
        let marquee = if placing {
            canvas_ui.disable();
            None
        } else {
            self.interact_nodes(&mut canvas_ui, rect, diagram);
            self.select_on_canvas(&background, &canvas_ui, diagram)
        };
        let mut x = rect.left() + (self.pan.x % 24.0);
        while x < rect.right() {
            let mut y = rect.top() + (self.pan.y % 24.0);
            while y < rect.bottom() {
                painter.circle_filled(egui::pos2(x, y), 0.8, theme::CANVAS_GRID);
                y += 24.0;
            }
            x += 24.0;
        }
        self.paint_cables(&painter, rect, diagram);
        for (index, node) in diagram.nodes().enumerate() {
            self.node(
                &painter,
                rect,
                &node,
                &self.finish.device().tinted(diagram.module_color(index)),
                diagram.selected_nodes().contains(&index),
            );
        }
        self.rich_panels(&mut canvas_ui, &painter, rect, diagram);
        if placing {
            self.place_module(ui, &background, &painter, diagram);
        } else {
            self.show_edit_menu(&canvas_ui, rect, diagram);
            self.show_connections(&mut canvas_ui, &painter, rect, diagram);
        }
        if let Some(marquee) = marquee {
            painter.rect_filled(marquee, 0, theme::ACCENT.gamma_multiply(0.14));
            painter.rect_stroke(
                marquee,
                0,
                Stroke::new(1.0, theme::ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        painter.text(
            rect.left_bottom() + egui::vec2(16.0, -16.0),
            Align2::LEFT_BOTTOM,
            "Wheel to zoom · middle-drag to pan · drag empty space to select",
            FontId::proportional(11.0),
            theme::MUTED,
        );
    }

    fn navigate(&mut self, background: &egui::Response, ui: &egui::Ui) {
        if self.connections.active() || self.edit_menu.is_some() || self.marquee_origin.is_some() {
            return;
        }
        if background.dragged_by(egui::PointerButton::Middle)
            || background.dragged_by(egui::PointerButton::Secondary)
        {
            self.pan += background.drag_delta();
        }
        if ui.rect_contains_pointer(background.rect)
            && let Some((cursor, scroll)) = ui.input(|input| {
                input
                    .pointer
                    .hover_pos()
                    .filter(|_| !input.pointer.any_down())
                    .map(|pos| (pos, input.smooth_scroll_delta().y))
            })
            && scroll != 0.0
        {
            let anchor = self.world(background.rect, cursor);
            self.zoom = (self.zoom * (scroll * WHEEL_ZOOM_SPEED).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
            self.pan += cursor - self.point(background.rect, anchor);
        }
    }

    fn select_on_canvas(
        &mut self,
        background: &egui::Response,
        ui: &egui::Ui,
        diagram: &mut Diagram,
    ) -> Option<Rect> {
        if self.connections.active() || self.edit_menu.is_some() {
            return None;
        }
        let primary = egui::PointerButton::Primary;
        if background.clicked()
            && let Some(pos) = background.interact_pointer_pos()
        {
            diagram.selected = self
                .cable_at(background.rect, diagram, pos)
                .map(Selection::Cable);
        }
        if background.drag_started_by(primary) {
            self.marquee_origin = ui.input(|input| input.pointer.press_origin());
        }
        let marquee = self
            .marquee_origin
            .zip(background.interact_pointer_pos())
            .map(|(origin, cursor)| Rect::from_two_pos(origin, ui.clip_rect().clamp(cursor)));
        if background.drag_stopped_by(primary)
            && let Some(bounds) = marquee
        {
            let world = Rect::from_min_max(
                self.world(background.rect, bounds.min),
                self.world(background.rect, bounds.max),
            );
            diagram.select_in(world);
            ui.ctx().request_repaint();
        }
        if !background.dragged_by(primary) {
            self.marquee_origin = None;
            return None;
        }
        marquee
    }

    fn cable_at(&self, rect: Rect, diagram: &Diagram, pos: Pos2) -> Option<usize> {
        diagram
            .graph
            .cables
            .iter()
            .enumerate()
            .filter_map(|(index, cable)| {
                let points = diagram
                    .cable_points(cable)
                    .map(|point| self.point(rect, point));
                let distance = curve_distance(points, pos);
                (distance < 9.0).then_some((index, distance))
            })
            .min_by(|left, right| left.1.total_cmp(&right.1))
            .map(|(index, _)| index)
    }

    fn show_edit_menu(&mut self, ui: &egui::Ui, rect: Rect, diagram: &mut Diagram) {
        if self.edit_menu.is_none()
            && !crate::presentation::midi_learn::claimed(ui)
            && !self.connections.active()
            && ui.rect_contains_pointer(rect)
            && let Some(position) = ui.input(|input| {
                input
                    .pointer
                    .button_clicked(egui::PointerButton::Secondary)
                    .then(|| input.pointer.interact_pos())
                    .flatten()
            })
        {
            let target = diagram
                .nodes()
                .rposition(|node| {
                    Rect::from_min_size(self.point(rect, node.position), node.size() * self.zoom)
                        .contains(position)
                })
                .map(EditTarget::Node)
                .or_else(|| {
                    self.cable_at(rect, diagram, position)
                        .map(EditTarget::Cable)
                });
            if let Some(target) = target {
                diagram.selected = Some(target.selection());
                self.edit_menu = Some(EditMenu { target, position });
            }
        }

        let Some(menu) = self.edit_menu else { return };
        let mut open = true;
        let remove = egui::Popup::new(
            ui.scope_id().with("sketch-edit-menu"),
            ui.ctx().clone(),
            menu.position,
            ui.layer_id(),
        )
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| match menu.target {
            EditTarget::Node(index) => {
                let node = &diagram.node(index);
                ui.strong(node.label());
                if ui.add(button("Focus module")).clicked() {
                    self.focus = Some(node.rect().expand(30.0));
                    ui.close();
                }
                if diagram
                    .graph
                    .cables
                    .iter()
                    .any(|cable| cable.source.node == index || cable.target.node == index)
                {
                    ui.small("Attached cables will also be removed.");
                }
                ui.add(button("Delete module")).clicked()
            }
            EditTarget::Cable(index) => {
                let cable = &diagram.graph.cables[index];
                let source = cable.source.node;
                let target = cable.target.node;
                ui.strong(format!(
                    "{} → {}",
                    diagram.node(source).label(),
                    diagram.node(target).label()
                ));
                if ui.add(button("Select source module")).clicked() {
                    diagram.selected = Some(Selection::node(source));
                    ui.close();
                }
                if ui.add(button("Select destination module")).clicked() {
                    diagram.selected = Some(Selection::node(target));
                    ui.close();
                }
                ui.add(button("Disconnect cable")).clicked()
            }
        })
        .is_some_and(|response| response.inner);
        if !open || remove {
            self.edit_menu = None;
        }
        if remove {
            diagram.remove(menu.target);
            self.connections = Connections::default();
            ui.ctx().request_repaint();
        }
    }

    fn place_module(
        &mut self,
        ui: &egui::Ui,
        background: &egui::Response,
        painter: &egui::Painter,
        diagram: &mut Diagram,
    ) {
        let Some(kind) = self.placement else { return };
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.placement = None;
            return;
        }
        let viewport = background.rect.intersect(ui.clip_rect());
        let cursor = background
            .interact_pointer_pos()
            .or_else(|| ui.input(|input| input.pointer.hover_pos()));
        if let Some(cursor) = cursor.filter(|&pos| viewport.contains(pos)) {
            let position = self.world(background.rect, cursor) - kind.size() * 0.5;
            let allowed = diagram.can_place(kind, position);
            if background.clicked() && allowed {
                diagram.add_module(kind, position);
                self.placement = None;
                ui.ctx().request_repaint();
                return;
            }
            let ghost = Rect::from_center_size(cursor, kind.size() * self.zoom);
            let border = if allowed {
                theme::ACCENT
            } else {
                Color32::LIGHT_RED
            };
            painter.rect_filled(ghost, theme::CARD_RADIUS, theme::PANEL.gamma_multiply(0.85));
            painter.rect_stroke(
                ghost,
                theme::CARD_RADIUS,
                Stroke::new(2.0, border),
                egui::StrokeKind::Inside,
            );
            painter.text(
                cursor,
                Align2::CENTER_CENTER,
                kind.display().title,
                FontId::monospace(14.0),
                border,
            );
            ui.ctx().set_cursor_icon(if allowed {
                egui::CursorIcon::Crosshair
            } else {
                egui::CursorIcon::NotAllowed
            });
        }
        painter.text(
            viewport.left_top() + egui::vec2(12.0, 12.0),
            Align2::LEFT_TOP,
            format!(
                "Place {} · click empty space · Esc cancels",
                kind.display().title
            ),
            FontId::proportional(13.0),
            theme::ACCENT,
        );
    }

    fn paint_cables(&self, painter: &egui::Painter, rect: Rect, diagram: &Diagram) {
        for (index, cable) in diagram.graph.cables.iter().enumerate() {
            let points = diagram
                .cable_points(cable)
                .map(|point| self.point(rect, point));
            let color = diagram.socket_color(SocketId {
                endpoint: cable.target,
                output: false,
            });
            let selected = diagram.selected == Some(Selection::Cable(index));
            if selected {
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    points,
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(9.0, color.gamma_multiply(0.13)),
                ));
            }
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                points,
                false,
                Color32::TRANSPARENT,
                Stroke::new(
                    if selected { 3.0 } else { 1.8 },
                    color.gamma_multiply(if selected { 1.0 } else { 0.7 }),
                ),
            ));
        }
    }

    fn show_connections(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        rect: Rect,
        diagram: &mut Diagram,
    ) {
        let cards: Vec<_> = diagram
            .nodes()
            .map(|node| {
                Rect::from_min_size(self.point(rect, node.position), node.size() * self.zoom)
            })
            .collect();
        let mut sockets = Vec::new();
        for id in diagram.socket_ids() {
            let endpoint = id.endpoint;
            let node = &diagram.node(endpoint.node);
            sockets.push(Socket {
                id,
                center: self.point(rect, node.port_position(id.output, endpoint.port)),
                knob: false,
            });
            if !id.output
                && let Some(column) = knob_column(node.settings, endpoint.port)
            {
                let controls = ControlSurface {
                    painter,
                    rect: cards[endpoint.node],
                    scale: self.zoom,
                    device: self.finish.device(),
                    density: ControlDensity::Standard,
                };
                let (knob, inset) = if let ModuleSettings::Oscillator(oscillator) = node.settings {
                    (oscillator.knob_rect(&controls, column), 34.0)
                } else {
                    (controls.knob_rect(column), 49.0)
                };
                sockets.push(Socket {
                    id,
                    center: knob.center_top() + egui::vec2(inset, 39.0) * self.zoom,
                    knob: true,
                });
            }
        }
        if let Some(request) = self
            .connections
            .show(ui, painter, self.zoom, &sockets, &cards, diagram)
        {
            let at = self.world(rect, request.at);
            if let Some(node) = diagram.add_connected(request.origin, request.port, at) {
                let placed = diagram.node(node).rect();
                let placed_on_screen =
                    Rect::from_min_max(self.point(rect, placed.min), self.point(rect, placed.max));
                if !rect.contains_rect(placed_on_screen) {
                    self.focus = Some(placed.expand(30.0));
                }
                ui.ctx().request_repaint();
            }
        }
    }

    fn rich_panels(
        &self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        rect: Rect,
        diagram: &mut Diagram,
    ) {
        for index in 0..diagram.node_views.len() {
            let node = &diagram.node(index);
            if !node.kind().has_controls() {
                continue;
            }
            let panel_rect =
                Rect::from_min_size(self.point(rect, node.position), node.size() * self.zoom);
            let controls = ControlSurface {
                painter,
                rect: panel_rect,
                scale: self.zoom,
                device: &self.finish.device().tinted(diagram.module_color(index)),
                density: ControlDensity::Standard,
            };
            module_controls::show(ui, &controls, diagram, index, true);
        }
    }

    fn interact_nodes(&self, ui: &mut egui::Ui, rect: Rect, diagram: &mut Diagram) {
        // Update module positions before deriving cable geometry.
        let mut movement = Vec2::ZERO;
        for index in 0..diagram.node_views.len() {
            let node = diagram.node(index);
            let node_rect =
                Rect::from_min_size(self.point(rect, node.position), node.size() * self.zoom);
            let description = node.kind().display().description;
            let body = ui.interact(
                node_rect,
                ui.scope_id().with(("sketch-node", index)),
                Sense::click(),
            );
            if body.clicked() {
                diagram.selected = Some(Selection::node(index));
            }
            let header = ModuleCard::header_rect(node_rect, self.zoom);
            let response = ui.interact(
                header,
                ui.scope_id().with(("sketch-header", index)),
                Sense::click_and_drag(),
            );
            let primary = egui::PointerButton::Primary;
            if response.clicked()
                || (response.drag_started_by(primary) && !diagram.selected_nodes().contains(&index))
            {
                diagram.selected = Some(Selection::node(index));
            }
            if response.dragged_by(primary) {
                movement = response.drag_delta() / self.zoom;
            }
            response
                .on_hover_text(description)
                .on_hover_cursor(egui::CursorIcon::Grab);
        }
        if movement != Vec2::ZERO {
            let Diagram {
                node_views,
                selected,
                ..
            } = diagram;
            if let Some(Selection::Nodes(indices)) = selected {
                for &index in indices.iter() {
                    node_views[index].position += movement;
                }
            }
        }
    }

    fn node(
        &self,
        painter: &egui::Painter,
        canvas: Rect,
        node: &NodeView<'_>,
        device: &theme::DeviceTheme,
        selected: bool,
    ) {
        let rect = Rect::from_min_size(self.point(canvas, node.position), node.size() * self.zoom);
        ModuleCard {
            controls: ControlSurface {
                painter,
                rect,
                scale: self.zoom,
                device,
                density: ControlDensity::Standard,
            },
        }
        .paint(node.label(), node.kind().display().category, selected);
        let font_size = (14.0 * self.zoom).max(10.0);
        let at = |x, y| rect.min + egui::vec2(x, y) * self.zoom;
        let mut y = 81.0;
        for &(label, value) in node.kind().display().fields {
            painter.text(
                at(14.0, y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(font_size * 0.85),
                theme::MUTED,
            );
            painter.text(
                at(node.size().x - 14.0, y),
                Align2::RIGHT_CENTER,
                value,
                FontId::monospace(font_size * 0.85),
                theme::TEXT,
            );
            y += 21.0;
        }
        for output in [false, true] {
            for (index, port) in node.kind().ports(output).iter().enumerate() {
                let position = self.point(canvas, node.port_position(output, index));
                let inset = egui::vec2(12.0 * self.zoom, 0.0);
                let color = if !output && node.kind().accepts_multiple(index) {
                    theme::MOD_ROUTE
                } else {
                    port.signal.color()
                };
                painter.text(
                    if output {
                        position - inset
                    } else {
                        position + inset
                    },
                    if output {
                        Align2::RIGHT_CENTER
                    } else {
                        Align2::LEFT_CENTER
                    },
                    port.label,
                    FontId::proportional(font_size * 0.9),
                    color,
                );
            }
        }
    }
}

fn knob_column(preview: ModuleSettings, input: usize) -> Option<u16> {
    if let (ModuleSettings::Oscillator(oscillator), 3) = (preview, input)
        && oscillator.shape.has_pulse()
    {
        return Some(5);
    }
    match (preview.kind(), input) {
        (ModuleKind::Lfo | ModuleKind::Oscillator, 0) => Some(0),
        (ModuleKind::Oscillator, 1) => Some(1),
        (ModuleKind::Lfo, 1) => Some(2),
        _ => None,
    }
}

fn curve_distance(points: [Pos2; 4], pos: Pos2) -> f32 {
    let mut previous = points[0];
    let mut closest = f32::INFINITY;
    for step in 1_u16..=32 {
        let t = f32::from(step) / 32.0;
        let s = 1.0 - t;
        let next = (points[0].to_vec2() * s * s * s
            + points[1].to_vec2() * 3.0 * s * s * t
            + points[2].to_vec2() * 3.0 * s * t * t
            + points[3].to_vec2() * t * t * t)
            .to_pos2();
        let segment = next - previous;
        let along = if segment.length_sq() > 0.0 {
            ((pos - previous).dot(segment) / segment.length_sq()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        closest = closest.min(pos.distance(previous + segment * along));
        previous = next;
    }
    closest
}

#[cfg(test)]
mod tests {
    use super::{Canvas, Diagram, EditTarget, Selection};
    use crate::oscillator::Waveform;
    use crate::presentation::routing_sketch::examples::modulation_study;
    use crate::presentation::routing_sketch::model::Endpoint;
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect};

    fn oscillator_preview(
        diagram: &Diagram,
        index: usize,
    ) -> &crate::instrument::OscillatorParameters {
        let super::ModuleSettings::Oscillator(preview) = &diagram.graph.modules[index] else {
            unreachable!("Test fixture requires an oscillator at this index");
        };
        preview
    }

    fn lfo_preview(diagram: &Diagram) -> &crate::instrument::LfoParameters {
        let super::ModuleSettings::Lfo(preview) = &diagram.graph.modules[3] else {
            unreachable!("Test fixture requires an LFO");
        };
        preview
    }

    fn envelope_preview(diagram: &Diagram) -> &crate::instrument::EnvelopeParameters {
        let super::ModuleSettings::Envelope(preview) = &diagram.graph.modules[2] else {
            unreachable!("Test fixture requires an envelope");
        };
        preview
    }

    fn frame(
        ctx: &egui::Context,
        canvas: &mut Canvas,
        diagram: &mut Diagram,
        events: Vec<Event>,
    ) -> Rect {
        frame_with_modifiers(ctx, canvas, diagram, events, Modifiers::NONE)
    }

    fn frame_with_modifiers(
        ctx: &egui::Context,
        canvas: &mut Canvas,
        diagram: &mut Diagram,
        events: Vec<Event>,
        modifiers: Modifiers,
    ) -> Rect {
        let mut viewport = Rect::NOTHING;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 900.0))),
                events: std::iter::once(Event::ModifiersChanged(modifiers))
                    .chain(events)
                    .collect(),
                ..Default::default()
            },
            |ui| {
                viewport = ui.available_rect_before_wrap();
                canvas.show(ui, diagram);
            },
        );
        output.textures_delta.clear();
        viewport
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn wheel_zooms_around_the_pointer_only_over_the_canvas() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let cursor = canvas.point(viewport, diagram.node(3).rect().center());
        let anchor = canvas.world(viewport, cursor);
        let initial_zoom = canvas.zoom;
        let wheel = |y| Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        };

        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(cursor), wheel(80.0)],
        );
        assert!(canvas.zoom > initial_zoom);
        assert!(canvas.point(viewport, anchor).distance(cursor) < 0.01);

        let zoomed_in = canvas.zoom;
        frame(&ctx, &mut canvas, &mut diagram, vec![wheel(-160.0)]);
        assert!(canvas.zoom < zoomed_in);
        assert!(canvas.point(viewport, anchor).distance(cursor) < 0.01);

        let zoomed_out = canvas.zoom;
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![
                Event::PointerMoved(viewport.max + egui::vec2(10.0, 10.0)),
                wheel(80.0),
            ],
        );
        assert!((canvas.zoom - zoomed_out).abs() < f32::EPSILON);
    }

    #[test]
    fn dragging_a_rectangle_selects_modules_that_move_together() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let start = canvas.point(viewport, egui::pos2(5.0, 0.0));
        let end = canvas.point(viewport, egui::pos2(355.0, 170.0));
        let original: Vec<_> = diagram.nodes().map(|node| node.position).collect();
        drag_at(&ctx, &mut canvas, &mut diagram, start, end - start);
        assert_eq!(diagram.selected_nodes(), &[0, 1]);
        assert_eq!(canvas.pan, egui::Vec2::ZERO);

        let header = canvas.point(viewport, original[1] + egui::vec2(40.0, 20.0));
        let delta = egui::vec2(70.0, 30.0);
        drag_at(&ctx, &mut canvas, &mut diagram, header, delta);
        assert_eq!(diagram.selected_nodes(), &[0, 1]);
        for (index, (node, before)) in diagram.nodes().zip(original).enumerate() {
            let expected = if index < 2 {
                before + delta / canvas.zoom
            } else {
                before
            };
            assert!(node.position.distance(expected) < 0.01);
        }
        assert_eq!(diagram.graph.cables.len(), 5);

        click_at(&ctx, &mut canvas, &mut diagram, start);
        assert!(diagram.selected.is_none());
    }

    #[test]
    fn middle_drag_pans_without_changing_selection() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = Diagram {
            selected: Some(Selection::Nodes(vec![0, 1])),
            ..modulation_study()
        };
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let start = viewport.min + egui::vec2(12.0, 12.0);
        let delta = egui::vec2(50.0, 40.0);
        let middle = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Middle,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start), middle(start, true)],
        );
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start + delta)],
        );
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![middle(start + delta, false)],
        );
        assert_eq!(canvas.pan, delta);
        assert_eq!(diagram.selected_nodes(), &[0, 1]);
    }

    #[test]
    fn dragging_a_module_does_not_pan_or_move_unrelated_modules() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let fixed = canvas.point(viewport, diagram.node(0).position);
        let mapping = diagram.node(1).position;
        let start = canvas.point(viewport, mapping + egui::vec2(40.0, 20.0));
        let delta = egui::vec2(50.0, -30.0);
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start + delta)],
        );
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![button(start + delta, false)],
        );
        assert!(
            canvas
                .point(viewport, diagram.node(0).position)
                .distance(fixed)
                < 0.01
        );
        assert!(
            diagram
                .node(1)
                .position
                .distance(mapping + delta / canvas.zoom)
                < 0.01
        );
        assert!(diagram.selected == Some(Selection::node(1)));
    }

    #[test]
    fn clicking_a_cable_selects_the_connection_instead_of_a_module() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let points = diagram.cable_points(&diagram.graph.cables[1]);
        let pos = canvas.point(viewport, points[0] + (points[3] - points[0]) * 0.5);
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(pos), button(pos, true)],
        );
        frame(&ctx, &mut canvas, &mut diagram, vec![button(pos, false)]);
        assert!(diagram.selected == Some(Selection::Cable(1)));
    }
    #[test]
    fn oscillator_knob_drag_is_bounded_and_does_not_pan_or_move_nodes() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let fixed = canvas.point(viewport, diagram.node(0).position);
        let oscillator = diagram.node(4).position;
        let start = canvas.point(viewport, oscillator + egui::vec2(50.0, 292.0));
        let initial = oscillator_preview(&diagram, 4).pitch;
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        let end = start - egui::vec2(0.0, 30.0 * canvas.zoom);
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(end)],
        );
        assert!(oscillator_preview(&diagram, 4).pitch > initial + 0.1);
        let end = start - egui::vec2(0.0, 1000.0);
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(end)],
        );
        frame(&ctx, &mut canvas, &mut diagram, vec![button(end, false)]);
        assert!((oscillator_preview(&diagram, 4).pitch - 1.0).abs() < f32::EPSILON);
        assert!(diagram.node(4).position.distance(oscillator) < 0.01);
        assert!(
            canvas
                .point(viewport, diagram.node(0).position)
                .distance(fixed)
                < 0.01
        );
    }

    #[test]
    fn fine_tune_mixer_and_pitch_sweep_edit_only_their_own_on_card_parameters() {
        use super::{ModuleKind, ModuleSettings};

        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = Diagram::default();
        let oscillator = diagram.add_module(ModuleKind::Oscillator, egui::pos2(0.0, 0.0));
        let mixer = diagram.add_module(ModuleKind::MonoMixer, egui::pos2(620.0, 0.0));
        let sweep = diagram.add_module(ModuleKind::PitchSweep, egui::pos2(1000.0, 0.0));
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let initial_pitch = oscillator_preview(&diagram, oscillator).pitch;
        for (index, position) in [
            (oscillator, (296.0, 292.0)),
            (mixer, (60.0, 104.0)),
            (sweep, (260.0, 104.0)),
        ] {
            let origin = diagram.node(index).position;
            let start = canvas.point(viewport, origin + egui::vec2(position.0, position.1));
            let delta = egui::vec2(0.0, -30.0 * canvas.zoom);
            drag_at(&ctx, &mut canvas, &mut diagram, start, delta);
            assert_eq!(diagram.node(index).position, origin);
        }
        let oscillator = oscillator_preview(&diagram, oscillator);
        assert!(oscillator.detune > 10.0);
        assert_eq!(oscillator.pitch.to_bits(), initial_pitch.to_bits());

        let ModuleSettings::MonoMixer(gains) = diagram.graph.modules[mixer] else {
            unreachable!("Expected a mono mixer");
        };
        assert!(gains[0] > 0.8);
        assert_eq!(
            gains[1].to_bits(),
            crate::instrument::DEFAULT_MIXER_GAIN.to_bits()
        );

        let ModuleSettings::PitchSweep(sweep) = diagram.graph.modules[sweep] else {
            unreachable!("Expected a pitch sweep");
        };
        let defaults = crate::pitch_sweep::PitchSweep::default();
        assert!(sweep.time_ms > 2.0 * defaults.time_ms);
        assert_eq!(sweep.start_hz.to_bits(), defaults.start_hz.to_bits());
        assert_eq!(sweep.end_hz.to_bits(), defaults.end_hz.to_bits());
    }

    #[test]
    fn transpose_snaps_and_accumulates_small_drag_movements() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let origin = diagram.node(4).position;
        let start = canvas.point(viewport, origin + egui::vec2(378.0, 292.0));
        let initial_pitch = oscillator_preview(&diagram, 4).pitch;
        let zoom = canvas.zoom;
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        for distance in 21_u16..=30 {
            let position = start - egui::vec2(0.0, f32::from(distance) * zoom);
            frame(
                &ctx,
                &mut canvas,
                &mut diagram,
                vec![Event::PointerMoved(position)],
            );
            if distance == 21 {
                assert_eq!(oscillator_preview(&diagram, 4).transpose, 7);
            }
        }
        let end = start - egui::vec2(0.0, 30.0 * zoom);
        frame(&ctx, &mut canvas, &mut diagram, vec![button(end, false)]);
        assert_eq!(oscillator_preview(&diagram, 4).transpose, 10);
        assert_eq!(
            oscillator_preview(&diagram, 4).pitch.to_bits(),
            initial_pitch.to_bits()
        );
        assert_eq!(diagram.node(4).position, origin);

        for _ in 0..2 {
            click_at(&ctx, &mut canvas, &mut diagram, start);
        }
        assert_eq!(oscillator_preview(&diagram, 4).transpose, 0);
    }

    #[test]
    fn sync_button_toggles_the_receiving_oscillator_and_keeps_the_cable() -> anyhow::Result<()> {
        use super::super::examples::xm_voice;
        use crate::application::audition::OSCILLATOR_SYNC_INPUT;

        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = xm_voice();
        let sync = diagram
            .graph
            .cables
            .iter()
            .find(|cable| cable.target.port == OSCILLATOR_SYNC_INPUT)
            .ok_or_else(|| anyhow::anyhow!("Missing sync cable"))?;
        let (source, target) = (sync.source, sync.target);
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let button = canvas.point(
            viewport,
            diagram.node(target.node).position + egui::vec2(529.0, 86.0),
        );

        for expected in [false, true] {
            click_at(&ctx, &mut canvas, &mut diagram, button);
            assert_eq!(
                oscillator_preview(&diagram, target.node).sync_enabled,
                expected
            );
            assert!(oscillator_preview(&diagram, source.node).sync_enabled);
            assert!(diagram.connection(source, target).is_some());
        }
        Ok(())
    }

    #[test]
    fn shift_knob_drag_is_precise_and_double_click_restores_default() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let start = canvas.point(viewport, diagram.node(4).position + egui::vec2(50.0, 292.0));
        let initial = oscillator_preview(&diagram, 4).pitch;
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        let end = start - egui::vec2(0.0, 18.0 * canvas.zoom);
        frame_with_modifiers(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(end)],
            Modifiers {
                shift: true,
                ..Modifiers::NONE
            },
        );
        assert!((oscillator_preview(&diagram, 4).pitch - initial - 0.01).abs() < 0.001);
        frame(&ctx, &mut canvas, &mut diagram, vec![button(end, false)]);
        for _ in 0..2 {
            frame(
                &ctx,
                &mut canvas,
                &mut diagram,
                vec![Event::PointerMoved(start), button(start, true)],
            );
            frame(&ctx, &mut canvas, &mut diagram, vec![button(start, false)]);
        }
        assert!((oscillator_preview(&diagram, 4).pitch - initial).abs() < 0.001);
    }

    #[test]
    fn oscillator_shape_and_connection_controls_select_their_own_targets() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let oscillator = diagram.node(4).position;
        let saw = canvas.point(viewport, oscillator + egui::vec2(210.0, 86.0));
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(saw), button(saw, true)],
        );
        frame(&ctx, &mut canvas, &mut diagram, vec![button(saw, false)]);
        assert_eq!(oscillator_preview(&diagram, 4).shape, Waveform::Saw);
        diagram.selected = None;
        let assignment = canvas.point(viewport, oscillator + egui::vec2(210.0, 384.0));
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(assignment), button(assignment, true)],
        );
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![button(assignment, false)],
        );
        assert!(diagram.selected == Some(Selection::Cable(4)));
    }
    fn click_at(ctx: &egui::Context, canvas: &mut Canvas, diagram: &mut Diagram, pos: Pos2) {
        frame(
            ctx,
            canvas,
            diagram,
            vec![Event::PointerMoved(pos), button(pos, true)],
        );
        frame(ctx, canvas, diagram, vec![button(pos, false)]);
    }

    fn drag_at(
        ctx: &egui::Context,
        canvas: &mut Canvas,
        diagram: &mut Diagram,
        start: Pos2,
        delta: egui::Vec2,
    ) {
        frame(
            ctx,
            canvas,
            diagram,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        frame(
            ctx,
            canvas,
            diagram,
            vec![Event::PointerMoved(start + delta)],
        );
        frame(ctx, canvas, diagram, vec![button(start + delta, false)]);
    }

    #[test]
    fn lfo_controls_are_independent_of_oscillator_controls_and_canvas_pan() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let fixed = canvas.point(viewport, diagram.node(0).position);
        let lfo = diagram.node(3).position;
        let triangle = canvas.point(viewport, lfo + egui::vec2(102.0, 86.0));
        click_at(&ctx, &mut canvas, &mut diagram, triangle);
        assert_eq!(
            lfo_preview(&diagram).shape,
            super::super::waveform::Shape::Triangle
        );
        assert_eq!(oscillator_preview(&diagram, 4).shape, Waveform::Sine);
        let phase = canvas.point(viewport, lfo + egui::vec2(220.0, 292.0));
        let delta = egui::vec2(0.0, -36.0 * canvas.zoom);
        drag_at(&ctx, &mut canvas, &mut diagram, phase, delta);
        assert!((lfo_preview(&diagram).phase - 0.2).abs() < 0.001);
        assert!((oscillator_preview(&diagram, 4).phase - 0.5).abs() < f32::EPSILON);
        assert!(
            canvas
                .point(viewport, diagram.node(0).position)
                .distance(fixed)
                < 0.01
        );
        assert!(diagram.node(3).position.distance(lfo) < 0.01);
    }

    #[test]
    fn filter_knobs_edit_independently_and_keep_the_wheel_cable() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = crate::presentation::routing_sketch::examples::starter();
        let filter_index = diagram
            .nodes()
            .position(|node| node.kind() == super::ModuleKind::Filter);
        let Some(index) = filter_index else {
            unreachable!("Starter must include a low-pass filter")
        };
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let position = diagram.node(index).position;
        let knob = canvas.point(viewport, position + egui::vec2(57.0, 101.0));
        let delta = egui::vec2(0.0, -36.0 * canvas.zoom);
        drag_at(&ctx, &mut canvas, &mut diagram, knob, delta);
        let super::ModuleSettings::Filter(filter) = diagram.graph.modules[index] else {
            unreachable!("Starter must include a low-pass filter")
        };
        assert!(filter.cutoff_hz() > 3_000.0);
        assert!(filter.resonance.abs() < f32::EPSILON);
        let resonance = canvas.point(viewport, position + egui::vec2(153.0, 101.0));
        drag_at(&ctx, &mut canvas, &mut diagram, resonance, delta);
        let super::ModuleSettings::Filter(updated) = diagram.graph.modules[index] else {
            unreachable!("Starter must include a low-pass filter")
        };
        assert_eq!(updated.cutoff.to_bits(), filter.cutoff.to_bits());
        assert!((updated.resonance - 0.2).abs() < 0.001);
        assert!(diagram.node(index).position.distance(position) < 0.01);
        assert!(diagram.graph.cables.iter().any(|cable| {
            cable.target.node == index
                && cable
                    .amount
                    .as_ref()
                    .is_some_and(|amount| (amount.value - 2.0).abs() < f32::EPSILON)
        }));
    }

    #[test]
    fn envelope_knob_changes_only_its_own_value_without_moving_the_card() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let envelope = diagram.node(2).position;
        let sustain = canvas.point(viewport, envelope + egui::vec2(270.0, 292.0));
        let delta = egui::vec2(0.0, 36.0 * canvas.zoom);
        let attack = envelope_preview(&diagram).attack;
        drag_at(&ctx, &mut canvas, &mut diagram, sustain, delta);
        assert!((envelope_preview(&diagram).sustain - 0.55).abs() < 0.001);
        assert!((envelope_preview(&diagram).attack - attack).abs() < f32::EPSILON);
        assert!((lfo_preview(&diagram).depth - 1.0).abs() < f32::EPSILON);
        assert!(diagram.node(2).position.distance(envelope) < 0.01);
    }

    #[test]
    fn modulation_assignment_strips_select_the_correct_shared_connections() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        for (node, cable) in [(2, 1), (3, 3), (4, 4)] {
            let pos = canvas.point(
                viewport,
                diagram.node(node).position + egui::vec2(210.0, 384.0),
            );
            click_at(&ctx, &mut canvas, &mut diagram, pos);
            assert!(diagram.selected == Some(Selection::Cable(cable)));
        }
    }
    #[test]
    fn knob_and_output_drags_connect_through_the_same_input() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let pitch = Endpoint { node: 4, port: 0 };
        let mapping = Endpoint { node: 1, port: 0 };
        let phase = Endpoint { node: 4, port: 1 };
        let envelope = Endpoint { node: 2, port: 0 };
        let knob = |canvas: &Canvas, diagram: &Diagram, column: f32| {
            canvas.point(
                viewport,
                diagram.node(4).position + egui::vec2(84.0 + column * 82.0, 292.0),
            )
        };
        let pitch_knob = knob(&canvas, &diagram, 0.0);
        let source = canvas.point(viewport, diagram.node(1).port_position(true, 0));
        let fixed = canvas.point(viewport, diagram.node(0).position);
        let original_pitch = oscillator_preview(&diagram, 4).pitch;
        drag_at(
            &ctx,
            &mut canvas,
            &mut diagram,
            pitch_knob,
            source - pitch_knob,
        );
        assert_eq!(diagram.graph.cables.len(), 6);
        assert!(
            diagram
                .incoming(pitch)
                .is_some_and(|i| diagram.graph.cables[i].source == mapping)
        );
        assert!(
            canvas
                .point(viewport, diagram.node(0).position)
                .distance(fixed)
                < 0.01
        );
        assert!((oscillator_preview(&diagram, 4).pitch - original_pitch).abs() < f32::EPSILON);

        let phase_knob = knob(&canvas, &diagram, 1.0);
        let source = canvas.point(viewport, diagram.node(2).port_position(true, 0));
        drag_at(&ctx, &mut canvas, &mut diagram, source, phase_knob - source);
        assert_eq!(diagram.graph.cables.len(), 6);
        assert!(
            diagram
                .incoming(phase)
                .is_some_and(|i| diagram.graph.cables[i].source == envelope)
        );
    }

    #[test]
    fn socket_drop_on_empty_canvas_opens_picker_but_incompatible_drop_does_not() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let pitch = canvas.point(viewport, diagram.node(4).position + egui::vec2(84.0, 292.0));
        let incompatible = canvas.point(viewport, diagram.node(3).port_position(true, 0));
        drag_at(&ctx, &mut canvas, &mut diagram, pitch, incompatible - pitch);
        assert_eq!(diagram.graph.cables.len(), 5);
        assert!(!canvas.connections.active());

        let blank = viewport.left_bottom() + egui::vec2(30.0, -150.0);
        drag_at(&ctx, &mut canvas, &mut diagram, pitch, blank - pitch);
        assert_eq!(diagram.graph.cables.len(), 5);
        assert!(canvas.connections.active());
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!canvas.connections.active());
    }
    #[test]
    fn placed_oscillator_is_unconnected_and_its_controls_are_independent() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        canvas.focus = Some(diagram.bounds().expand(500.0));
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let location = canvas.point(viewport, egui::pos2(1080.0, 1100.0));
        let original_pitch = oscillator_preview(&diagram, 4).pitch;
        canvas.begin_placement(super::ModuleKind::Oscillator);
        click_at(&ctx, &mut canvas, &mut diagram, location);
        assert_eq!(diagram.nodes().len(), 6);
        assert_eq!(diagram.graph.cables.len(), 5);
        assert_eq!(diagram.node(5).title, "Oscillator 2");
        assert!(diagram.selected == Some(Selection::node(5)));
        let second_knob =
            canvas.point(viewport, diagram.node(5).position + egui::vec2(50.0, 292.0));
        frame(&ctx, &mut canvas, &mut diagram, vec![]);
        drag_at(
            &ctx,
            &mut canvas,
            &mut diagram,
            second_knob,
            egui::vec2(0.0, -24.0),
        );
        assert!(oscillator_preview(&diagram, 5).pitch > original_pitch);
        assert!((oscillator_preview(&diagram, 4).pitch - original_pitch).abs() < f32::EPSILON);
    }

    #[test]
    fn create_and_connect_rejects_mismatches_and_supports_either_direction() {
        use super::super::model::{ModuleKind, NewPort, SocketId};
        let mut diagram = modulation_study();
        let pitch = SocketId {
            endpoint: Endpoint { node: 4, port: 0 },
            output: false,
        };
        let keyboard = SocketId {
            endpoint: Endpoint { node: 0, port: 1 },
            output: true,
        };
        let occupied = diagram.node(1).position;
        let choices: Vec<_> = diagram.compatible_new(pitch).collect();
        assert_eq!(choices.len(), 3);
        assert!(
            choices
                .iter()
                .any(|choice| choice.kind == ModuleKind::PitchSweep)
        );
        assert!(
            choices
                .iter()
                .any(|choice| choice.kind == ModuleKind::NoteToPitch)
        );
        assert!(choices[0].kind == ModuleKind::Mapping);
        assert!(
            diagram
                .add_connected(
                    pitch,
                    NewPort {
                        kind: ModuleKind::Lfo,
                        index: 0
                    },
                    occupied
                )
                .is_none()
        );
        assert_eq!(diagram.nodes().len(), 5);
        assert_eq!(diagram.graph.cables.len(), 5);

        let prior_cards: Vec<_> = diagram.nodes().map(|node| node.rect()).collect();
        assert_eq!(diagram.add_connected(pitch, choices[0], occupied), Some(5));
        assert!(
            prior_cards
                .iter()
                .all(|rect| !rect.intersects(diagram.node(5).rect()))
        );
        assert_eq!(diagram.graph.cables[5].source.node, 5);
        assert_eq!(diagram.graph.cables[5].target, pitch.endpoint);

        assert_eq!(
            diagram.add_connected(
                keyboard,
                NewPort {
                    kind: ModuleKind::Envelope,
                    index: 0
                },
                occupied
            ),
            Some(6)
        );
        assert_eq!(diagram.graph.cables[6].source, keyboard.endpoint);
        assert_eq!(diagram.graph.cables[6].target.node, 6);
    }

    #[test]
    fn right_click_picks_the_visible_module_or_cable() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let module = canvas.point(viewport, diagram.node(3).position + egui::vec2(88.0, 292.0));
        let cable = diagram.cable_points(&diagram.graph.cables[1]);
        let wire = canvas.point(viewport, cable[0] + (cable[3] - cable[0]) * 0.5);
        for (pos, target) in [(module, EditTarget::Node(3)), (wire, EditTarget::Cable(1))] {
            for pressed in [true, false] {
                frame(
                    &ctx,
                    &mut canvas,
                    &mut diagram,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Secondary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            assert!(canvas.edit_menu.is_some_and(|menu| menu.target == target));
            assert!(diagram.selected == Some(target.selection()));
            assert_eq!(diagram.graph.cables.len(), 5);
            canvas.edit_menu = None;
            frame(&ctx, &mut canvas, &mut diagram, vec![]);
        }
    }

    #[test]
    fn deleting_a_module_removes_its_links_and_keeps_surviving_routes() {
        let mut diagram = modulation_study();
        diagram.remove(EditTarget::Node(2));
        assert_eq!(diagram.nodes().len(), 4);
        assert_eq!(diagram.graph.cables.len(), 3);
        let routes: Vec<_> = diagram
            .graph
            .cables
            .iter()
            .map(|cable| {
                (
                    diagram.node(cable.source.node).title,
                    diagram.node(cable.target.node).title,
                )
            })
            .collect();
        assert_eq!(
            routes,
            [
                ("Keyboard", "Mapping"),
                ("Mapping", "LFO"),
                ("LFO", "Oscillator")
            ]
        );

        diagram.remove(EditTarget::Cable(1));
        assert_eq!(diagram.nodes().len(), 4);
        assert_eq!(diagram.graph.cables.len(), 2);
        assert!(diagram.incoming(Endpoint { node: 2, port: 0 }).is_none());
        assert!(diagram.selected.is_none());
    }

    #[test]
    fn removing_modules_allows_unique_names_and_placement_after_empty_fit() {
        let mut diagram = modulation_study();
        diagram.add_module(super::ModuleKind::Oscillator, egui::pos2(1900.0, 0.0));
        diagram.add_module(super::ModuleKind::Oscillator, egui::pos2(2440.0, 0.0));
        diagram.remove(EditTarget::Node(5));
        let added = diagram.add_module(super::ModuleKind::Oscillator, egui::pos2(1900.0, 0.0));
        assert_ne!(diagram.node(5).title, diagram.node(added).title);

        while !diagram.node_views.is_empty() {
            diagram.remove(EditTarget::Node(0));
        }
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        assert!(diagram.graph.cables.is_empty());
        canvas.begin_placement(super::ModuleKind::Oscillator);
        click_at(&ctx, &mut canvas, &mut diagram, viewport.center());
        assert_eq!(diagram.nodes().len(), 1);
        assert!(diagram.node(0).position.is_finite());
    }
}
