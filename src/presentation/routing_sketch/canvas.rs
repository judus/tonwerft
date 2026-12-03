use super::{
    canvas_geometry::{CableEnd, CanvasGeometry, CanvasOptions, snap_node},
    connections::{Connections, Socket},
    effect_panel::ModuleMeters,
    model::{Connection, Diagram, EditTarget, ModuleKind, NodeView, Selection, SocketId},
    module_controls,
};
use crate::presentation::{
    components::{ControlSurface, PanelBody, PanelSlots, button, panel_face, panel_material},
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
    pub(super) options: CanvasOptions,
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
    node_drag_position: Option<Pos2>,
    node_order: Vec<usize>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            options: CanvasOptions::default(),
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
            node_drag_position: None,
            node_order: Vec::new(),
        }
    }
}

impl Canvas {
    fn point(&self, rect: Rect, world: Pos2) -> Pos2 {
        rect.center() + self.pan + (world - self.center) * self.zoom
    }

    pub(super) fn replace_graph(&mut self) {
        self.connections = Connections::default();
        self.placement = None;
        self.edit_menu = None;
        self.marquee_origin = None;
        self.node_drag_position = None;
        self.node_order.clear();
        self.focus = None;
    }

    pub(super) fn begin_placement(&mut self, kind: ModuleKind) {
        self.connections = Connections::default();
        self.placement = Some(kind);
        self.edit_menu = None;
        self.marquee_origin = None;
    }

    fn screen_rect(&self, viewport: Rect, world: Rect) -> Rect {
        Rect::from_min_size(self.point(viewport, world.min), world.size() * self.zoom)
    }

    fn faceplate(&self, viewport: Rect, node: &NodeView<'_>) -> PanelSlots {
        PanelSlots::zoomed(self.screen_rect(viewport, node.faceplate_rect()), self.zoom)
    }

    fn world(&self, rect: Rect, screen: Pos2) -> Pos2 {
        self.center + (screen - rect.center() - self.pan) / self.zoom
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        diagram: &mut Diagram,
        meters: ModuleMeters<'_>,
    ) {
        let (background, painter) =
            ui.allocate_painter(ui.available_size().max(Vec2::ZERO), Sense::click_and_drag());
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
        self.node_order
            .extend(self.node_order.len()..diagram.node_views.len());
        let placing = self.placement.is_some();
        self.navigate(&background, &canvas_ui);
        let marquee = if placing {
            canvas_ui.disable();
            None
        } else {
            self.update_nodes(&canvas_ui, diagram);
            self.select_on_canvas(&background, &canvas_ui, diagram)
        };
        // Raise the selection while preserving the relative order within it.
        self.node_order
            .sort_by_key(|index| diagram.selected_nodes().contains(index));
        self.paint_grid(&painter, rect);
        self.show_cards(&mut canvas_ui, &painter, rect, diagram, placing, meters);
        if placing {
            self.place_module(ui, &background, &painter, diagram);
        } else {
            self.show_edit_menu(&canvas_ui, rect, diagram);
            self.show_connection_picker(&canvas_ui, rect, diagram);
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

    fn geometry(&self, viewport: Rect) -> CanvasGeometry {
        CanvasGeometry {
            zoom: self.zoom,
            grid_origin: self.point(viewport, Pos2::ZERO),
            options: self.options,
        }
    }

    fn paint_grid(&self, painter: &egui::Painter, viewport: Rect) {
        let geometry = self.geometry(viewport);
        let origin = geometry.grid_origin;
        let mut spacing = geometry.grid_step();
        // Keep the grid legible at low zoom by showing every second line as needed.
        while spacing < 16.0 {
            spacing *= 2.0;
        }
        let first = viewport.min
            + egui::vec2(
                (origin.x - viewport.left()).rem_euclid(spacing),
                (origin.y - viewport.top()).rem_euclid(spacing),
            );
        let mut x = first.x;
        while x < viewport.right() {
            let mut y = first.y;
            while y < viewport.bottom() {
                painter.circle_filled(egui::pos2(x, y), 0.8, theme::CANVAS_GRID);
                y += spacing;
            }
            x += spacing;
        }
    }

    fn navigate(&mut self, background: &egui::Response, ui: &egui::Ui) {
        if self.connections.active() || self.edit_menu.is_some() || self.marquee_origin.is_some() {
            return;
        }
        // Card bodies consume drags to shield controls behind them. Pan
        // gestures can still start on an empty part of a card.
        if ui.input(|input| input.pointer.middle_down() || input.pointer.secondary_down())
            && let Some(id) = ui.ctx().dragged_id()
            && (id == background.id
                || self
                    .node_order
                    .iter()
                    .any(|&index| id == Self::body_id(ui, index)))
            && let Some(response) = ui.ctx().read_response(id)
        {
            self.pan += response.drag_delta();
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
        let geometry = self.geometry(rect);
        diagram
            .graph
            .cables
            .iter()
            .enumerate()
            .filter_map(|(index, cable)| {
                let [start, end] = self.cable_ends(rect, diagram, cable);
                let distance = geometry.cable(start, end).distance(pos);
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
            let target = self
                .node_at(rect, diagram, position)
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
            if let EditTarget::Node(removed) = menu.target {
                self.node_order.retain(|&index| index != removed);
                for index in &mut self.node_order {
                    if *index > removed {
                        *index -= 1;
                    }
                }
            }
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
            let position = snap_node(
                self.world(background.rect, cursor) - kind.size() * 0.5,
                self.options.snap_to_grid,
            );
            let allowed = diagram.can_place(kind, position);
            if background.clicked() && allowed {
                diagram.add_module(kind, position);
                self.placement = None;
                ui.ctx().request_repaint();
                return;
            }
            let ghost =
                self.screen_rect(background.rect, Rect::from_min_size(position, kind.size()));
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
                ghost.center(),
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

    fn port_socket(&self, viewport: Rect, node: &NodeView<'_>, id: SocketId) -> Socket {
        let edge = self.point(viewport, node.port_edge(id.output, id.endpoint.port));
        Socket {
            id,
            center: Socket::jack_center(edge, id.output, self.zoom),
            plate_edge: edge,
        }
    }

    fn cable_ends(&self, viewport: Rect, diagram: &Diagram, cable: &Connection) -> [CableEnd; 2] {
        [(cable.source, true), (cable.target, false)].map(|(endpoint, output)| {
            let node = diagram.node(endpoint.node);
            CableEnd {
                anchor: self.point(viewport, node.port_edge(output, endpoint.port)),
                card: self.screen_rect(viewport, node.rect()),
            }
        })
    }

    fn node_at(&self, viewport: Rect, diagram: &Diagram, position: Pos2) -> Option<usize> {
        let world = self.world(viewport, position);
        self.node_order
            .iter()
            .rev()
            .copied()
            .find(|&index| diagram.node(index).rect().contains(world))
    }

    fn paint_cables(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        diagram: &Diagram,
    ) -> Vec<Vec<egui::Shape>> {
        let mut leads = vec![Vec::new(); diagram.node_views.len()];
        let geometry = self.geometry(rect);
        let cables = &diagram.graph.cables;
        let selected = match diagram.selected {
            Some(Selection::Cable(index)) => Some(index),
            _ => None,
        };
        let ordered = cables
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != selected)
            .chain(selected.map(|index| (index, &cables[index])));
        for (index, cable) in ordered {
            let [start, end] = self.cable_ends(rect, diagram, cable);
            let path = geometry.cable(start, end);
            let color = diagram.socket_color(SocketId {
                endpoint: cable.target,
                output: false,
            });
            let selected = Some(index) == selected;
            let glow = Stroke::new(9.0, color.gamma_multiply(0.13));
            let wire = Stroke::new(
                if selected { 3.0 } else { 1.8 },
                color.gamma_multiply(if selected { 1.0 } else { 0.7 }),
            );
            if selected {
                path.paint(painter, glow);
            }
            path.paint(painter, wire);
            // The inset portions belong to their own cards.
            for (node, edge, output) in [
                (cable.source.node, start.anchor, true),
                (cable.target.node, end.anchor, false),
            ] {
                let line = [edge, Socket::jack_center(edge, output, self.zoom)];
                if selected {
                    leads[node].push(egui::Shape::line_segment(line, glow));
                }
                leads[node].push(egui::Shape::line_segment(line, wire));
            }
        }
        leads
    }

    fn show_cards(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        viewport: Rect,
        diagram: &mut Diagram,
        placing: bool,
        meters: ModuleMeters<'_>,
    ) {
        let mut sockets = vec![Vec::new(); diagram.node_views.len()];
        for id in diagram.socket_ids() {
            let index = id.endpoint.node;
            sockets[index].push(self.port_socket(viewport, &diagram.node(index), id));
        }
        let cursor = ui
            .input(|input| input.pointer.interact_pos())
            .filter(|&pos| ui.clip_rect().contains(pos));
        let card_under_pointer = cursor.and_then(|pos| self.node_at(viewport, diagram, pos));
        let hovered = cursor
            .zip(card_under_pointer)
            .and_then(|(pos, index)| Socket::under_pointer(&sockets[index], self.zoom, pos));
        if !placing {
            self.connections.update(
                ui,
                &sockets,
                hovered,
                cursor,
                card_under_pointer.is_some(),
                diagram,
            );
        }

        let mut leads = self.paint_cables(painter, viewport, diagram);
        if let Some(cursor) = cursor {
            self.connections.paint_drag(
                painter,
                self.geometry(viewport),
                |index| self.screen_rect(viewport, diagram.node(index).rect()),
                cursor,
                hovered,
                diagram,
            );
        }

        // Register and paint a complete card before starting the next one.
        // Egui resolves overlapping widgets on this layer in registration order.
        let canvas_clip = ui.clip_rect();
        for &index in &self.node_order {
            let node = diagram.node(index);
            let bounds = self.screen_rect(viewport, node.rect());
            if !ui.is_rect_visible(bounds) {
                continue;
            }
            ui.set_clip_rect(canvas_clip.intersect(bounds));
            let painter = &painter.with_clip_rect(bounds);
            let slots = self.faceplate(viewport, &node);
            let finish = node.appearance.finish.unwrap_or(self.finish);
            let device = &finish.device().tinted(diagram.module_color(index));
            Self::register_node(ui, index, &node, bounds, slots.header());
            self.node(painter, viewport, &node, device);
            if node.kind().has_controls() {
                let surface = ControlSurface {
                    painter,
                    slots,
                    device,
                };
                module_controls::show(ui, &surface, diagram, index, true, meters);
            }
            painter.extend(std::mem::take(&mut leads[index]));
            self.connections.show_sockets(
                ui,
                painter,
                self.zoom,
                &sockets[index],
                diagram,
                hovered,
            );
            if diagram.selected_nodes().contains(&index) {
                painter.rect_stroke(
                    bounds,
                    0,
                    Stroke::new(1.5, device.accent),
                    egui::StrokeKind::Inside,
                );
            }
            ui.set_clip_rect(canvas_clip);
        }
    }

    fn show_connection_picker(&mut self, ui: &egui::Ui, rect: Rect, diagram: &mut Diagram) {
        if let Some(request) = self.connections.show_picker(ui, diagram) {
            let at = self.world(rect, request.at);
            if let Some(node) =
                diagram.add_connected(request.origin, request.port, at, self.options.snap_to_grid)
            {
                let placed = diagram.node(node).rect();
                let placed_on_screen = self.screen_rect(rect, placed);
                if !rect.contains_rect(placed_on_screen) {
                    self.focus = Some(placed.expand(30.0));
                }
                ui.ctx().request_repaint();
            }
        }
    }

    fn body_id(ui: &egui::Ui, index: usize) -> egui::Id {
        ui.scope_id().with(("sketch-node", index))
    }

    fn header_id(ui: &egui::Ui, index: usize) -> egui::Id {
        ui.scope_id().with(("sketch-header", index))
    }

    fn register_node(ui: &egui::Ui, index: usize, node: &NodeView<'_>, bounds: Rect, header: Rect) {
        // The full card blocks both clicks and drags aimed at cards behind it.
        ui.interact(bounds, Self::body_id(ui, index), Sense::click_and_drag());
        let display = node.kind().display();
        ui.interact(header, Self::header_id(ui, index), Sense::click_and_drag())
            .on_hover_text(format!(
                "{} · {}\n{}",
                node.label(),
                display.category,
                display.description
            ))
            .on_hover_cursor(egui::CursorIcon::Grab);
    }

    fn update_nodes(&mut self, ui: &egui::Ui, diagram: &mut Diagram) {
        // Egui resolves interaction against the last frame's widgets. Read their
        // responses before painting so moved cards and cables share new geometry.
        let mut movement = Vec2::ZERO;
        for index in 0..diagram.node_views.len() {
            if ui
                .ctx()
                .read_response(Self::body_id(ui, index))
                .is_some_and(|r| r.clicked())
            {
                diagram.selected = Some(Selection::node(index));
            }
            let Some(response) = ui.ctx().read_response(Self::header_id(ui, index)) else {
                continue;
            };
            let primary = egui::PointerButton::Primary;
            if response.clicked()
                || (response.drag_started_by(primary) && !diagram.selected_nodes().contains(&index))
            {
                diagram.selected = Some(Selection::node(index));
            }
            let position = diagram.node(index).position;
            if response.drag_started_by(primary) {
                self.node_drag_position = Some(position);
                self.node_order.retain(|&other| other != index);
                self.node_order.push(index);
            }
            if response.dragged_by(primary)
                && let Some(free) = &mut self.node_drag_position
            {
                *free += response.drag_delta() / self.zoom;
                movement = snap_node(*free, self.options.snap_to_grid) - position;
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.node_drag_position = None;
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
    ) {
        let rect = self.screen_rect(canvas, node.rect());
        if !painter.clip_rect().intersects(rect) {
            return;
        }
        let faceplate = self.faceplate(canvas, node);
        let body = if node.kind().has_controls() {
            PanelBody::SplitAtKnobs
        } else {
            PanelBody::Continuous
        };
        faceplate.paint(painter, device, node.label(), 0.0, body);
        let footer = Rect::from_min_max(faceplate.bounds().left_bottom(), rect.max);
        panel_material::paint(painter, footer, panel_face(device));
        let pixel = painter.pixels_per_point().recip();
        painter.hline(
            footer.x_range(),
            footer.top(),
            Stroke::new(pixel, theme::CANVAS),
        );
        let font_size = (14.0 * self.zoom).max(8.0);
        let mut y = faceplate.header().bottom() + 19.0 * self.zoom;
        let inset = 12.0 * self.zoom;
        for &(label, value) in node.kind().display().fields {
            painter.text(
                egui::pos2(rect.left() + inset, y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(font_size * 0.85),
                theme::MUTED,
            );
            painter.text(
                egui::pos2(rect.right() - inset, y),
                Align2::RIGHT_CENTER,
                value,
                FontId::monospace(font_size * 0.85),
                theme::TEXT,
            );
            y += 21.0 * self.zoom;
        }
        self.port_labels(painter, canvas, node, footer, font_size);
    }

    fn port_labels(
        &self,
        painter: &egui::Painter,
        canvas: Rect,
        node: &NodeView<'_>,
        footer: Rect,
        font_size: f32,
    ) {
        let kind = node.kind();
        let inset = 12.0 * self.zoom;
        for output in [false, true] {
            let opposite_count = kind.ports(!output).len();
            for (index, port) in kind.ports(output).iter().enumerate() {
                let edge = self.point(canvas, node.port_edge(output, index));
                let position = Socket::jack_center(edge, output, self.zoom);
                let color = if !output && kind.accepts_multiple(index) {
                    theme::MOD_ROUTE
                } else {
                    port.signal.color()
                };
                let mut label = egui::text::LayoutJob::simple_singleline(
                    port.label.to_owned(),
                    FontId::proportional(font_size * 0.9),
                    color,
                );
                let room = if index < opposite_count {
                    footer.width() * 0.5
                } else {
                    footer.width()
                };
                label.wrap.max_width = (room - (edge.x - position.x).abs() - inset * 1.5).max(0.0);
                label.wrap.max_rows = 1;
                let label = painter.layout_job(label);
                let x = if output {
                    position.x - inset - label.size().x
                } else {
                    position.x + inset
                };
                painter.galley(
                    egui::pos2(x, position.y - label.size().y * 0.5),
                    label,
                    color,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Canvas, Diagram, EditTarget, Selection, SocketId};
    use crate::oscillator::Waveform;
    use crate::presentation::routing_sketch::canvas_geometry::{CablePath, CableStyle};
    use crate::presentation::routing_sketch::examples::modulation_study;
    use crate::presentation::routing_sketch::model::{Endpoint, ModuleSettings};
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect};

    fn oscillator_preview(
        diagram: &Diagram,
        index: usize,
    ) -> &crate::instrument::OscillatorParameters {
        let ModuleSettings::Oscillator(preview) = &diagram.graph.modules[index] else {
            unreachable!("Test fixture requires an oscillator at this index");
        };
        preview
    }

    fn lfo_preview(diagram: &Diagram) -> &crate::instrument::LfoParameters {
        let ModuleSettings::Lfo(preview) = &diagram.graph.modules[3] else {
            unreachable!("Test fixture requires an LFO");
        };
        preview
    }

    fn envelope_preview(diagram: &Diagram) -> &crate::instrument::EnvelopeParameters {
        let ModuleSettings::Envelope(preview) = &diagram.graph.modules[2] else {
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
        let (viewport, _) = render_frame(ctx, canvas, diagram, events, modifiers);
        viewport
    }

    fn render_frame(
        ctx: &egui::Context,
        canvas: &mut Canvas,
        diagram: &mut Diagram,
        events: Vec<Event>,
        modifiers: Modifiers,
    ) -> (Rect, Vec<egui::epaint::ClippedShape>) {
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
                canvas.show(
                    ui,
                    diagram,
                    super::ModuleMeters {
                        device: 0,
                        snapshot: &crate::playback::rack::mix::Meters::default(),
                    },
                );
            },
        );
        output.textures_delta.clear();
        (viewport, output.shapes)
    }

    fn on_face<T>(
        ctx: &egui::Context,
        canvas: &Canvas,
        viewport: Rect,
        diagram: &Diagram,
        index: usize,
        locate: impl FnOnce(&super::ControlSurface<'_>) -> T,
    ) -> T {
        let painter = ctx.layer_painter(egui::LayerId::background());
        locate(&super::ControlSurface {
            slots: canvas.faceplate(viewport, &diagram.node(index)),
            painter: &painter,
            device: canvas.finish.device(),
        })
    }

    fn knob_position(
        ctx: &egui::Context,
        canvas: &Canvas,
        viewport: Rect,
        diagram: &Diagram,
        index: usize,
        slot: (u16, u16),
    ) -> Pos2 {
        on_face(ctx, canvas, viewport, diagram, index, |face| {
            face.knob_center(face.knob_slot(slot.0, slot.1))
        })
    }

    fn jack(
        canvas: &Canvas,
        viewport: Rect,
        diagram: &Diagram,
        endpoint: Endpoint,
        output: bool,
    ) -> Pos2 {
        canvas
            .port_socket(
                viewport,
                &diagram.node(endpoint.node),
                SocketId { endpoint, output },
            )
            .center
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
        let card = canvas.point(viewport, diagram.node(0).rect().center());
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(card), middle(card, true)],
        );
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(card + delta)],
        );
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![middle(card + delta, false)],
        );
        assert!((canvas.pan - 2.0 * delta).length() < 0.01);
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
    fn patched_jacks_are_inside_the_plate_and_visible_wires_reach_them() -> anyhow::Result<()> {
        use anyhow::Context as _;

        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let (viewport, shapes) =
            render_frame(&ctx, &mut canvas, &mut diagram, vec![], Modifiers::NONE);
        for node in diagram.nodes() {
            let face = canvas.faceplate(viewport, &node).bounds();
            assert!(
                shapes.iter().all(|shape| !matches!(
                    &shape.shape,
                    egui::Shape::Circle(circle)
                        if face.contains(circle.center)
                            && circle.fill == crate::presentation::theme::CANVAS
                )),
                "Only the connector plate should have patch sockets"
            );
        }
        let cable = &diagram.graph.cables[1];
        for (endpoint, output_port) in [(cable.source, true), (cable.target, false)] {
            let node = diagram.node(endpoint.node);
            let socket = canvas.port_socket(
                viewport,
                &node,
                SocketId {
                    endpoint,
                    output: output_port,
                },
            );
            let bounds = canvas.screen_rect(viewport, node.rect());
            let circle = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Circle(circle)
                        if circle.center.distance(socket.center) < 0.01
                            && circle.fill == crate::presentation::theme::CANVAS =>
                    {
                        Some(circle)
                    }
                    _ => None,
                })
                .context("The connected jack has a visible socket")?;
            let jack =
                Rect::from_center_size(circle.center, egui::Vec2::splat(2.0 * circle.radius));
            assert!(bounds.shrink(0.5).contains_rect(jack));
            let edge = socket.plate_edge;
            assert!(shapes.iter().any(|shape| matches!(
                &shape.shape,
                egui::Shape::LineSegment { points, .. }
                    if points[0].distance(edge) < 0.01 && points[1].distance(socket.center) < 0.01
            )));
        }
        Ok(())
    }

    #[test]
    fn a_dragged_card_paints_its_background_above_a_covered_jack_and_lead() -> anyhow::Result<()> {
        use anyhow::Context as _;

        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let lfo_start = diagram.node(3).position;
        let oscillator = diagram.node(4).position;
        let header = canvas
            .faceplate(viewport, &diagram.node(3))
            .header()
            .center();
        let destination = oscillator + egui::vec2(-50.0, 285.0);
        let delta = (destination - lfo_start) * canvas.zoom;
        drag_at(&ctx, &mut canvas, &mut diagram, header, delta);
        assert_eq!(diagram.selected_nodes(), &[3]);
        let (_, shapes) = render_frame(&ctx, &mut canvas, &mut diagram, vec![], Modifiers::NONE);
        let port = diagram.graph.cables[4].target;
        let socket = canvas.port_socket(
            viewport,
            &diagram.node(port.node),
            SocketId {
                endpoint: port,
                output: false,
            },
        );
        let front_plate = shapes.iter().rposition(|shape| matches!(
            &shape.shape,
            egui::Shape::Rect(plate)
                if plate.rect.contains(socket.center)
                    && plate.fill.a() == 255
                    && shape.clip_rect == canvas.screen_rect(viewport, diagram.node(3).rect())
        )).context("The foreground card covers the jack")?;
        let jack = shapes
            .iter()
            .position(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::Circle(circle)
                        if circle.center.distance(socket.center) < 0.01
                            && circle.fill == crate::presentation::theme::CANVAS
                )
            })
            .context("The rear card paints its jack")?;
        let lead = shapes
            .iter()
            .position(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::LineSegment { points, .. }
                        if points[0].distance(socket.plate_edge) < 0.01
                            && points[1].distance(socket.center) < 0.01
                )
            })
            .context("The rear card paints its cable lead")?;
        assert!(lead < jack && jack < front_plate);
        Ok(())
    }

    #[test]
    fn covered_knobs_and_jacks_cannot_receive_input_through_the_front_card() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let oscillator = diagram.node(4).position;
        diagram.node_views[3].position = oscillator + egui::vec2(-50.0, 110.0);
        diagram.selected = Some(Selection::node(3));
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let pitch = oscillator_preview(&diagram, 4).pitch;
        let knob = knob_position(&ctx, &canvas, viewport, &diagram, 4, (0, 5));
        drag_at(
            &ctx,
            &mut canvas,
            &mut diagram,
            knob,
            egui::vec2(0.0, -45.0),
        );
        assert_eq!(
            oscillator_preview(&diagram, 4).pitch.to_bits(),
            pitch.to_bits()
        );
        assert_eq!(diagram.selected_nodes(), &[3]);
        assert_eq!(canvas.pan, egui::Vec2::ZERO);

        let hidden_input = Endpoint { node: 4, port: 1 };
        let hidden_jack = jack(&canvas, viewport, &diagram, hidden_input, false);
        click_at(&ctx, &mut canvas, &mut diagram, hidden_jack);
        assert!(!canvas.connections.active());

        let source = jack(
            &canvas,
            viewport,
            &diagram,
            Endpoint { node: 2, port: 0 },
            true,
        );
        let cables = diagram.graph.cables.clone();
        drag_at(
            &ctx,
            &mut canvas,
            &mut diagram,
            source,
            hidden_jack - source,
        );
        assert!(diagram.graph.cables == cables);
        assert!(!canvas.connections.active());

        // Select the oscillator from its uncovered header. Its jack should work again.
        let header = canvas
            .faceplate(viewport, &diagram.node(4))
            .header()
            .center();
        click_at(&ctx, &mut canvas, &mut diagram, header);
        assert_eq!(diagram.selected_nodes(), &[4]);
        click_at(&ctx, &mut canvas, &mut diagram, hidden_jack);
        assert!(canvas.connections.active());
    }

    #[test]
    fn clicking_a_cable_selects_it_in_both_styles() {
        for style in [CableStyle::Curved, CableStyle::RightAngle] {
            let ctx = egui::Context::default();
            let mut canvas = Canvas::default();
            canvas.options.cable_style = style;
            canvas.options.snap_to_grid = true;
            let mut diagram = modulation_study();
            let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
            let [start, end] = canvas.cable_ends(viewport, &diagram, &diagram.graph.cables[1]);
            let path = canvas.geometry(viewport).cable(start, end);
            let pos = match path {
                CablePath::Curve(points) => points[0].lerp(points[3], 0.5),
                CablePath::Segments(points) => points[1].lerp(points[2], 0.5),
            };
            click_at(&ctx, &mut canvas, &mut diagram, pos);
            assert!(diagram.selected == Some(Selection::Cable(1)));
        }
    }

    #[test]
    fn grid_snaps_placement_and_accumulates_small_drag_steps() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        canvas.options.snap_to_grid = true;
        let mut diagram = Diagram::default();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let kind = super::ModuleKind::Keyboard;
        let cursor = canvas.point(viewport, egui::pos2(53.0, 77.0) + kind.size() * 0.5);
        canvas.begin_placement(kind);
        click_at(&ctx, &mut canvas, &mut diagram, cursor);
        assert_eq!(diagram.node(0).position, egui::pos2(48.0, 72.0));

        frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let start = canvas
            .faceplate(viewport, &diagram.node(0))
            .header()
            .center();
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        let mut cursor = start;
        for distance in (4_u16..=32).step_by(4) {
            cursor = start + egui::vec2(f32::from(distance) * canvas.zoom, 0.0);
            frame(
                &ctx,
                &mut canvas,
                &mut diagram,
                vec![Event::PointerMoved(cursor)],
            );
        }
        frame(&ctx, &mut canvas, &mut diagram, vec![button(cursor, false)]);
        assert_eq!(diagram.node(0).position, egui::pos2(72.0, 72.0));
    }

    #[test]
    fn oscillator_knob_drag_is_bounded_and_does_not_pan_or_move_nodes() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let fixed = canvas.point(viewport, diagram.node(0).position);
        let oscillator = diagram.node(4).position;
        let start = knob_position(&ctx, &canvas, viewport, &diagram, 4, (0, 5));
        let initial = oscillator_preview(&diagram, 4).pitch;
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        let end = start - egui::vec2(0.0, 30.0 * canvas.zoom * super::PanelSlots::CONTROL_SCALE);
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
        use super::ModuleKind;

        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = Diagram::default();
        let oscillator = diagram.add_module(ModuleKind::Oscillator, egui::pos2(0.0, 0.0));
        let mixer = diagram.add_module(ModuleKind::MonoMixer, egui::pos2(620.0, 0.0));
        let sweep = diagram.add_module(ModuleKind::PitchSweep, egui::pos2(1000.0, 0.0));
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let initial_pitch = oscillator_preview(&diagram, oscillator).pitch;
        for (index, slot) in [(oscillator, (3, 5)), (mixer, (0, 3)), (sweep, (2, 3))] {
            let origin = diagram.node(index).position;
            let start = knob_position(&ctx, &canvas, viewport, &diagram, index, slot);
            let delta = egui::vec2(0.0, -30.0 * canvas.zoom * super::PanelSlots::CONTROL_SCALE);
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
        let start = knob_position(&ctx, &canvas, viewport, &diagram, 4, (4, 5));
        let initial_pitch = oscillator_preview(&diagram, 4).pitch;
        let zoom = canvas.zoom * super::PanelSlots::CONTROL_SCALE;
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
        let button = on_face(&ctx, &canvas, viewport, &diagram, target.node, |face| {
            face.choice_slot(5, 6).center()
        });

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
        let start = knob_position(&ctx, &canvas, viewport, &diagram, 4, (0, 5));
        let initial = oscillator_preview(&diagram, 4).pitch;
        frame(
            &ctx,
            &mut canvas,
            &mut diagram,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        let end = start - egui::vec2(0.0, 18.0 * canvas.zoom * super::PanelSlots::CONTROL_SCALE);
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
    fn choosing_a_waveform_preserves_the_oscillators_cables() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let saw = on_face(&ctx, &canvas, viewport, &diagram, 4, |face| {
            face.choice_slot(1, 5).center()
        });
        let cables = diagram.graph.cables.clone();
        click_at(&ctx, &mut canvas, &mut diagram, saw);
        assert_eq!(oscillator_preview(&diagram, 4).shape, Waveform::Saw);
        assert!(diagram.graph.cables == cables);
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
        let triangle = on_face(&ctx, &canvas, viewport, &diagram, 3, |face| {
            face.choice_slot(1, 8).center()
        });
        click_at(&ctx, &mut canvas, &mut diagram, triangle);
        assert_eq!(
            lfo_preview(&diagram).shape,
            super::super::waveform::Shape::Triangle
        );
        assert_eq!(oscillator_preview(&diagram, 4).shape, Waveform::Sine);
        let phase = knob_position(&ctx, &canvas, viewport, &diagram, 3, (1, 3));
        let delta = egui::vec2(0.0, -36.0 * canvas.zoom * super::PanelSlots::CONTROL_SCALE);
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
        let knob = knob_position(&ctx, &canvas, viewport, &diagram, index, (0, 3));
        let delta = egui::vec2(0.0, -36.0 * canvas.zoom * super::PanelSlots::CONTROL_SCALE);
        drag_at(&ctx, &mut canvas, &mut diagram, knob, delta);
        let ModuleSettings::Filter(filter) = diagram.graph.modules[index] else {
            unreachable!("Starter must include a low-pass filter")
        };
        assert!(filter.cutoff_hz() > 3_000.0);
        assert!(filter.resonance.abs() < f32::EPSILON);
        let resonance = knob_position(&ctx, &canvas, viewport, &diagram, index, (1, 3));
        drag_at(&ctx, &mut canvas, &mut diagram, resonance, delta);
        let ModuleSettings::Filter(updated) = diagram.graph.modules[index] else {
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
        let sustain = knob_position(&ctx, &canvas, viewport, &diagram, 2, (2, 4));
        let delta = egui::vec2(0.0, 36.0 * canvas.zoom * super::PanelSlots::CONTROL_SCALE);
        let attack = envelope_preview(&diagram).attack;
        drag_at(&ctx, &mut canvas, &mut diagram, sustain, delta);
        assert!((envelope_preview(&diagram).sustain - 0.55).abs() < 0.001);
        assert!((envelope_preview(&diagram).attack - attack).abs() < f32::EPSILON);
        assert!((lfo_preview(&diagram).depth - 1.0).abs() < f32::EPSILON);
        assert!(diagram.node(2).position.distance(envelope) < 0.01);
    }

    #[test]
    fn connector_plate_jacks_connect_in_either_direction() {
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let mut diagram = modulation_study();
        let viewport = frame(&ctx, &mut canvas, &mut diagram, vec![]);
        let pitch = Endpoint { node: 4, port: 0 };
        let mapping = Endpoint { node: 1, port: 0 };
        let phase = Endpoint { node: 4, port: 1 };
        let envelope = Endpoint { node: 2, port: 0 };
        let pitch_jack = jack(&canvas, viewport, &diagram, pitch, false);
        let source = jack(&canvas, viewport, &diagram, mapping, true);
        let fixed = canvas.point(viewport, diagram.node(0).position);
        let original_pitch = oscillator_preview(&diagram, 4).pitch;
        drag_at(
            &ctx,
            &mut canvas,
            &mut diagram,
            pitch_jack,
            source - pitch_jack,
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

        let phase_jack = jack(&canvas, viewport, &diagram, phase, false);
        let source = jack(&canvas, viewport, &diagram, envelope, true);
        drag_at(&ctx, &mut canvas, &mut diagram, source, phase_jack - source);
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
        let pitch = jack(
            &canvas,
            viewport,
            &diagram,
            Endpoint { node: 4, port: 0 },
            false,
        );
        let incompatible = jack(
            &canvas,
            viewport,
            &diagram,
            Endpoint { node: 3, port: 0 },
            true,
        );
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
        let second_knob = knob_position(&ctx, &canvas, viewport, &diagram, 5, (0, 5));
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
        use super::super::model::{ModuleKind, NewPort};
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
                    occupied,
                    false,
                )
                .is_none()
        );
        assert_eq!(diagram.nodes().len(), 5);
        assert_eq!(diagram.graph.cables.len(), 5);

        let prior_cards: Vec<_> = diagram.nodes().map(|node| node.rect()).collect();
        assert_eq!(
            diagram.add_connected(pitch, choices[0], occupied, true),
            Some(5)
        );
        let position = diagram.node(5).position;
        assert_eq!(position, super::snap_node(position, true));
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
                occupied,
                false,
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
        let [start, end] = canvas.cable_ends(viewport, &diagram, &diagram.graph.cables[1]);
        let wire = start.anchor.lerp(end.anchor, 0.5);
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
