use eframe::egui;

use super::{
    canvas::{self, Canvas},
    canvas_geometry::{CableStyle, CanvasOptions},
    editor_inspector,
    effect_panel::ModuleMeters,
    graph_history::History,
    instrument_view::{self, PanelMode},
    model::{Diagram, ModuleKind},
    panel_layout::PanelLayout,
    rack_panel::{RackFrame, paint_title},
};
use crate::presentation::{
    components::{ButtonIcon, icon_button, panel_material},
    theme,
};

const TOOLBAR_HEIGHT: f32 = 42.0;

pub(super) enum ToolbarAction {
    Save,
    Close,
}

#[derive(Default)]
pub(super) struct Editor {
    pub(super) source: Option<usize>,
    pub(super) diagram: Diagram,
    canvas: Canvas,
    front_panel: bool,
    history: History,
}

impl Editor {
    pub(super) fn open(source: usize, mut diagram: Diagram) -> Self {
        diagram.selected = None;
        Self {
            source: Some(source),
            diagram,
            ..Self::default()
        }
    }

    pub(super) fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        finish: theme::Finish,
        default_name: &str,
    ) -> Option<ToolbarAction> {
        let name = self.diagram.appearance.label_or(default_name);
        let (bar, painter) = ui.allocate_painter(
            egui::vec2(ui.available_width(), TOOLBAR_HEIGHT),
            egui::Sense::hover(),
        );
        let finish = self.diagram.appearance.finish.unwrap_or(finish);
        let paint = finish.device().tinted(self.diagram.appearance.color).plate[0];
        panel_material::paint_header(&painter, bar.rect, paint);
        let mut controls = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("instrument-editor-toolbar")
                .max_rect(bar.rect.shrink2(egui::vec2(10.0, 0.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        controls.spacing_mut().item_spacing.x = 6.0;
        controls.spacing_mut().button_padding = egui::vec2(6.0, 4.0);
        let size = [RackFrame::HEADER_BUTTON; 2];
        let close = controls
            .add_sized(size, icon_button(ButtonIcon::Close))
            .accessible_name("Back to Rack")
            .on_hover_text("Back to Rack");
        let save = controls
            .add_sized(size, icon_button(ButtonIcon::Save))
            .accessible_name("Save Instrument")
            .on_hover_text("Save Instrument");
        let (icon, hint) = if self.front_panel {
            (ButtonIcon::FrontPanel, "Show Modules")
        } else {
            (ButtonIcon::ModuleGraph, "Show Front Panel")
        };
        if controls
            .add_sized(size, icon_button(icon).selected(self.front_panel))
            .accessible_name(hint)
            .on_hover_text(hint)
            .clicked()
        {
            self.front_panel = !self.front_panel;
        }
        let title = controls.available_rect_before_wrap();
        paint_title(
            &painter,
            name,
            egui::Rect::from_x_y_ranges(title.x_range(), bar.rect.y_range()),
        );
        if close.clicked() {
            Some(ToolbarAction::Close)
        } else {
            save.clicked().then_some(ToolbarAction::Save)
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        finish: theme::Finish,
        default_name: &str,
        options: CanvasOptions,
        meters: ModuleMeters<'_>,
    ) {
        self.history_shortcuts(ui);
        let before = self.diagram.clone();
        editor_inspector::show(ui, &mut self.diagram, default_name, finish);
        let finish = self.diagram.appearance.finish.unwrap_or(finish);
        if self.front_panel {
            egui::ScrollArea::vertical().show(ui, |ui| {
                instrument_view::show(
                    ui,
                    &mut self.diagram,
                    finish,
                    PanelMode {
                        editing: true,
                        meters,
                    },
                );
            });
        } else {
            self.canvas.finish = finish;
            self.canvas.options = options;
            self.canvas.show(ui, &mut self.diagram, meters);
        }
        let dragging = ui.input(|input| input.pointer.any_down());
        self.history.record(before, &self.diagram, dragging);
    }

    fn history_shortcuts(&mut self, ui: &egui::Ui) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let (undo, redo) = ui.input_mut(|input| {
            let redo = input.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            ) || input.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
            let undo = !redo && input.consume_key(egui::Modifiers::COMMAND, egui::Key::Z);
            (undo, redo)
        });
        self.apply_history(undo, redo);
    }

    fn apply_history(&mut self, undo: bool, redo: bool) {
        if (undo && self.history.undo(&mut self.diagram))
            || (redo && self.history.redo(&mut self.diagram))
        {
            self.canvas.replace_graph();
        }
    }

    pub(super) fn edit_menu(&mut self, ui: &mut egui::Ui) {
        let undo = ui.add_enabled(self.history.can_undo(), egui::Button::new("Undo"));
        let redo = ui.add_enabled(self.history.can_redo(), egui::Button::new("Redo"));
        self.apply_history(undo.clicked(), redo.clicked());
        ui.separator();
        if self.front_panel {
            if ui.button("Auto-arrange Panel").clicked() {
                let before = self.diagram.clone();
                self.diagram.panel = Some(PanelLayout::generate(&self.diagram));
                self.history.record(before, &self.diagram, false);
                ui.close();
            }
        } else {
            ui.menu_button("Add Module", |ui| {
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    .show(ui, |ui| {
                        for kind in ModuleKind::ALL {
                            if ui.button(kind.display().title).clicked() {
                                self.canvas.begin_placement(kind);
                                ui.close();
                            }
                        }
                    });
            });
        }
    }

    pub(super) fn view_menu(&mut self, ui: &mut egui::Ui, options: &mut CanvasOptions) {
        if !self.front_panel {
            self.canvas_menu(ui, options);
            ui.separator();
        }
    }

    fn canvas_menu(&mut self, ui: &mut egui::Ui, options: &mut CanvasOptions) {
        ui.menu_button("Cable Style", |ui| {
            for (style, label) in [
                (CableStyle::Curved, "Curved"),
                (CableStyle::RightAngle, "90°"),
            ] {
                if ui
                    .selectable_value(&mut options.cable_style, style, label)
                    .clicked()
                {
                    ui.close();
                }
            }
        });
        if ui
            .checkbox(&mut options.snap_to_grid, "Snap to Grid")
            .changed()
        {
            ui.close();
        }
        ui.separator();
        if ui.button("Fit View").clicked() {
            self.canvas.fit_requested = true;
            ui.close();
        }
        ui.menu_button("Focus", |ui| {
            for (kind, label) in [
                (ModuleKind::Envelope, "Envelope"),
                (ModuleKind::Lfo, "LFO"),
                (ModuleKind::Oscillator, "Oscillator"),
            ] {
                let node = self.diagram.nodes().find(|node| node.kind() == kind);
                if ui
                    .add_enabled(node.is_some(), egui::Button::new(label))
                    .clicked()
                    && let Some(node) = node
                {
                    self.canvas.focus = Some(node.rect().expand(30.0));
                    ui.close();
                }
            }
        });
        ui.add(
            egui::Slider::new(&mut self.canvas.zoom, canvas::MIN_ZOOM..=canvas::MAX_ZOOM)
                .text("Zoom")
                .suffix("×"),
        );
    }
}
