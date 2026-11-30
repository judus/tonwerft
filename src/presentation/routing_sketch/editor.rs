use eframe::egui::{self, RichText};

use super::{
    appearance_inspector,
    canvas::{self, Canvas},
    instrument_view,
    model::{Diagram, ModuleKind, Selection, Signal},
    panel_layout::PanelLayout,
};
use crate::presentation::theme;

#[derive(Default)]
pub(super) struct Editor {
    pub(super) source: Option<usize>,
    pub(super) diagram: Diagram,
    canvas: Canvas,
    front_panel: bool,
    inspect_appearance: bool,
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

    pub(super) fn show(&mut self, ui: &mut egui::Ui, finish: theme::Finish, default_name: &str) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.front_panel, false, "Modules");
            ui.selectable_value(&mut self.front_panel, true, "Front Panel");
            ui.toggle_value(&mut self.inspect_appearance, "Appearance");
            if self.front_panel {
                ui.separator();
                ui.add(egui::Label::new("Drag module headings to arrange the panel").truncate());
            }
        });
        if self.inspect_appearance {
            appearance_inspector::show(ui, &mut self.diagram, default_name, finish);
        }
        if self.front_panel {
            egui::ScrollArea::vertical().show(ui, |ui| {
                instrument_view::show(ui, &mut self.diagram, finish, true);
            });
        } else {
            egui::Panel::bottom("instrument-cables")
                .show_separator_line(false)
                .show(ui, |ui| Self::cable_toolbar(ui, &mut self.diagram));
            self.canvas.finish = finish;
            self.canvas.show(ui, &mut self.diagram);
        }
    }

    pub(super) fn edit_menu(&mut self, ui: &mut egui::Ui) {
        if self.front_panel {
            if ui.button("Auto-arrange Panel").clicked() {
                self.diagram.panel = Some(PanelLayout::generate(&self.diagram));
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

    pub(super) fn view_menu(&mut self, ui: &mut egui::Ui) {
        if !self.front_panel {
            self.canvas_menu(ui);
            ui.separator();
        }
    }

    pub(super) fn canvas_menu(&mut self, ui: &mut egui::Ui) {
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

    fn cable_toolbar(ui: &mut egui::Ui, diagram: &mut Diagram) {
        ui.horizontal_wrapped(|ui| {
            if let Some(Selection::Cable(index)) = diagram.selected {
                let cable = &mut diagram.graph.cables[index];
                let source = &diagram.node_views[cable.source.node];
                let target = &diagram.node_views[cable.target.node];
                let output =
                    &diagram.graph.modules[cable.source.node].kind().ports(true)[cable.source.port];
                let input = &diagram.graph.modules[cable.target.node].kind().ports(false)
                    [cable.target.port];
                if let Some(amount) = &mut cable.amount {
                    let label = ui.label("Cable amount");
                    ui.add(
                        egui::DragValue::new(&mut amount.value)
                            .range(-amount.maximum..=amount.maximum)
                            .speed(amount.maximum / 120.0)
                            .max_decimals(2)
                            .suffix(format!(" {}", amount.unit)),
                    )
                    .labelled_by(label.id);
                    ui.separator();
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} to {} · {}",
                            source.appearance.label_or(&source.title),
                            target.appearance.label_or(&target.title),
                            input.label
                        ))
                        .color(output.signal.color()),
                    )
                    .truncate(),
                )
                .on_hover_text(format!(
                    "{} · {} to {} · {}\n{}",
                    source.appearance.label_or(&source.title),
                    output.label,
                    target.appearance.label_or(&target.title),
                    input.label,
                    diagram.cable_notes[index]
                ));
            } else {
                for signal in [
                    Signal::Note,
                    Signal::Gate,
                    Signal::Control,
                    Signal::Audio,
                    Signal::Sync,
                ] {
                    ui.colored_label(signal.color(), signal.label());
                }
                ui.colored_label(theme::MOD_ROUTE, "Offset modulation");
                ui.label(
                    RichText::new(format!(
                        "{} modules / {} connections",
                        diagram.nodes().len(),
                        diagram.graph.cables.len()
                    ))
                    .small()
                    .color(theme::MUTED),
                );
            }
        });
    }
}
