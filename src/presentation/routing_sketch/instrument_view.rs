//! A faceplate lays out controls bound to modules in an instrument.

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use crate::presentation::{
    components::{ControlSurface, PanelBody, PanelSlots, panel_material},
    theme::{self, DeviceTheme, Finish},
};

use super::{
    effect_panel::ModuleMeters,
    model::{Diagram, ModuleKind, Selection},
    module_controls,
    panel_layout::PanelLayout,
    rack_panel::{self, FACEPLATE_INSET, GAP},
    routing_switch_panel,
};

const SECTION_HEADER: f32 = 28.0;
const SCALE: f32 = PanelSlots::CONTROL_SCALE;
const TEXT_INSET: f32 = PanelSlots::INSET;
const DRAG_HANDLE_SPACE: f32 = TEXT_INSET;

#[derive(Clone, Copy)]
pub(super) struct PanelMode<'a> {
    pub(super) editing: bool,
    pub(super) meters: ModuleMeters<'a>,
}

pub(super) fn show(ui: &mut egui::Ui, diagram: &mut Diagram, finish: Finish, mode: PanelMode<'_>) {
    let generated;
    let layout = if let Some(layout) = &diagram.panel {
        layout
    } else {
        generated = PanelLayout::generate(diagram);
        &generated
    };
    if layout.sections.is_empty() {
        ui.label("This instrument has no front-panel controls.");
        return;
    }
    let width = ui.available_width();
    let faceplate = Faceplate::new(diagram, layout, width, ui.painter());
    let finish = diagram.appearance.finish.unwrap_or(finish);
    let device = finish.device();
    let (panel, painter) = ui.allocate_painter(egui::vec2(width, faceplate.height), Sense::hover());
    painter.rect_filled(panel.rect, 0, rack_panel::instrument_tray(finish));
    faceplate.show_sections(ui, diagram, &painter, panel.rect.min, device, mode);
}

struct Faceplate {
    sections: Vec<Section>,
    height: f32,
}

struct Section {
    name: String,
    bounds: Rect,
    controls: Vec<Control>,
}

struct Control {
    module: usize,
    bounds: Rect,
}

impl Faceplate {
    fn new(diagram: &Diagram, layout: &PanelLayout, width: f32, painter: &egui::Painter) -> Self {
        let mut sections: Vec<_> = layout
            .sections
            .iter()
            .map(|section| Section {
                name: section.title.clone(),
                bounds: Rect::NOTHING,
                controls: section
                    .modules
                    .iter()
                    .map(|&module| Control {
                        module,
                        bounds: Rect::from_min_size(
                            Pos2::ZERO,
                            egui::vec2(control_width(diagram, module, painter), PanelSlots::HEIGHT),
                        ),
                    })
                    .collect(),
            })
            .collect();
        let content_width = width - 2.0 * FACEPLATE_INSET;
        let half_width = (content_width - GAP) / 2.0;
        let widest = sections
            .iter()
            .flat_map(|section| &section.controls)
            .map(|control| control.bounds.width())
            .fold(ModuleKind::Oscillator.size().x * SCALE, f32::max);
        let columns = if half_width >= widest { 2 } else { 1 };
        let mut bottom = FACEPLATE_INSET;
        for (index, row) in sections.chunks_mut(columns).enumerate() {
            let mut origin =
                egui::pos2(FACEPLATE_INSET, bottom + if index == 0 { 0.0 } else { GAP });
            let section_width = if row.len() == 2 {
                half_width
            } else {
                content_width
            };
            for section in row {
                section.place(origin, section_width);
                bottom = bottom.max(section.bounds.bottom());
                origin.x += section_width + GAP;
            }
        }
        Self {
            sections,
            height: bottom + FACEPLATE_INSET,
        }
    }

    fn show_sections(
        &self,
        ui: &mut egui::Ui,
        diagram: &mut Diagram,
        painter: &egui::Painter,
        origin: Pos2,
        device: &DeviceTheme,
        mode: PanelMode<'_>,
    ) {
        let offset = origin.to_vec2();
        let instrument_theme = device.tinted(diagram.appearance.color);
        for section in &self.sections {
            let section_bounds = section.bounds.translate(offset);
            panel_material::paint_header(
                painter,
                Rect::from_min_size(
                    section_bounds.min,
                    egui::vec2(section_bounds.width(), SECTION_HEADER),
                ),
                instrument_theme.plate[0].lerp_to_gamma(device.accent, 0.12),
            );
            painter.text(
                section_bounds.min + egui::vec2(TEXT_INSET, SECTION_HEADER / 2.0),
                Align2::LEFT_CENTER,
                &section.name,
                FontId::monospace(15.0),
                theme::TEXT,
            );

            for control in &section.controls {
                let bounds = control.bounds.translate(offset);
                if !ui.is_rect_visible(bounds) {
                    continue;
                }
                let slots = PanelSlots::new(bounds);
                let appearance = diagram.node(control.module).appearance;
                let module_theme = appearance
                    .finish
                    .map_or(*device, |finish| *finish.device())
                    .tinted(diagram.module_color(control.module));
                slots.paint(
                    painter,
                    &module_theme,
                    diagram.node(control.module).label(),
                    DRAG_HANDLE_SPACE,
                    PanelBody::SplitAtKnobs,
                );
                if mode.editing {
                    let heading = slots.header();
                    let label = diagram.node(control.module).label();
                    let response = ui
                        .interact(
                            heading,
                            ui.scope_id().with(("panel-drag", control.module)),
                            Sense::click_and_drag(),
                        )
                        .accessible_name(format!("Select {label}"))
                        .on_hover_text(format!("{label}\nClick to select. Drag to arrange."));
                    if response.clicked() {
                        diagram.selected = Some(Selection::node(control.module));
                    }
                    response.dnd_set_drag_payload(PanelDrag(control.module));
                    if diagram.selected_nodes().contains(&control.module) {
                        painter.hline(
                            heading.x_range(),
                            heading.bottom(),
                            Stroke::new(1.0, device.accent),
                        );
                    }
                    let grip = heading.right_center() - egui::vec2(TEXT_INSET, 0.0);
                    for y in [-4.0, 0.0, 4.0] {
                        painter.circle_filled(grip + egui::vec2(0.0, y), 1.25, device.accent);
                    }
                }
                let surface = ControlSurface {
                    painter,
                    slots,
                    device: &module_theme,
                };
                module_controls::show(ui, &surface, diagram, control.module, false, mode.meters);
            }
        }
        if mode.editing && ui.is_enabled() {
            self.finish_drag(ui, diagram, painter, offset, device);
        }
    }

    fn finish_drag(
        &self,
        ui: &egui::Ui,
        diagram: &mut Diagram,
        painter: &egui::Painter,
        offset: Vec2,
        device: &DeviceTheme,
    ) {
        let Some(payload) = egui::DragAndDrop::payload::<PanelDrag>(ui.ctx()) else {
            return;
        };
        let (pos, released) = ui.input(|input| {
            (
                input.pointer.hover_pos(),
                input.pointer.button_released(egui::PointerButton::Primary),
            )
        });
        let clip = ui.clip_rect();
        let Some(pos) = pos.filter(|&pos| clip.contains(pos)) else {
            return;
        };
        if !released {
            let margin = 24.0;
            if pos.y < clip.top() + margin {
                ui.scroll_with_delta(egui::vec2(0.0, 12.0));
            } else if pos.y > clip.bottom() - margin {
                ui.scroll_with_delta(egui::vec2(0.0, -12.0));
            }
        }
        let Some((section, slot, mark)) = self.drop_target(pos - offset) else {
            return;
        };
        painter.line_segment(
            mark.map(|point| point + offset),
            Stroke::new(3.0, device.accent),
        );
        if released {
            egui::DragAndDrop::clear_payload(ui.ctx());
            let mut panel = diagram
                .panel
                .take()
                .unwrap_or_else(|| PanelLayout::generate(diagram));
            panel.move_module(payload.0, section, slot);
            diagram.panel = Some(panel);
        }
    }

    fn drop_target(&self, pointer: Pos2) -> Option<(usize, usize, [Pos2; 2])> {
        let (index, section) = self
            .sections
            .iter()
            .enumerate()
            .find(|(_, section)| section.bounds.contains(pointer))?;
        for (slot, control) in section.controls.iter().enumerate() {
            let bounds = control.bounds;
            if bounds.expand(GAP / 2.0).contains(pointer) {
                let after = pointer.x >= bounds.center().x;
                let x = if after { bounds.right() } else { bounds.left() };
                return Some((
                    index,
                    slot + usize::from(after),
                    [egui::pos2(x, bounds.top()), egui::pos2(x, bounds.bottom())],
                ));
            }
        }
        let bottom = section.bounds.top() + SECTION_HEADER;
        Some((
            index,
            0,
            [
                egui::pos2(section.bounds.left(), bottom),
                egui::pos2(section.bounds.right(), bottom),
            ],
        ))
    }
}

#[derive(Clone, Copy)]
struct PanelDrag(usize);

impl Section {
    fn place(&mut self, origin: Pos2, width: f32) {
        let mut remaining = self.controls.as_mut_slice();
        let mut bottom = origin.y + SECTION_HEADER;
        while let Some((first, rest)) = remaining.split_first() {
            let mut row_width = first.bounds.width();
            let row_count = 1 + rest
                .iter()
                .take_while(|control| {
                    let next_width = row_width + GAP + control.bounds.width();
                    if next_width > width {
                        return false;
                    }
                    row_width = next_width;
                    true
                })
                .count();
            let (row, next) = remaining.split_at_mut(row_count);
            let extra = (width - row_width).max(0.0) / row.iter().map(|_| 1.0).sum::<f32>();
            let top = bottom + GAP;
            bottom = top + PanelSlots::HEIGHT;
            let right = origin.x + width;
            let mut left = origin.x;
            let Some((last, leading)) = row.split_last_mut() else {
                unreachable!("A row always contains its first control");
            };
            for control in leading {
                let size = egui::vec2(control.bounds.width() + extra, PanelSlots::HEIGHT);
                control.bounds = Rect::from_min_size(egui::pos2(left, top), size);
                left = control.bounds.right() + GAP;
            }
            last.bounds = Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom));
            remaining = next;
        }
        self.bounds = Rect::from_min_max(origin, egui::pos2(origin.x + width, bottom));
    }
}

fn control_width(diagram: &Diagram, index: usize, painter: &egui::Painter) -> f32 {
    let node = diagram.node(index);
    let kind = node.kind();
    let controls = if kind == ModuleKind::RoutingSwitch {
        routing_switch_panel::compact_width(diagram, index)
    } else {
        kind.size().x * SCALE
    };
    PanelSlots::minimum_width(painter, node.label(), controls, DRAG_HANDLE_SPACE)
}

#[cfg(test)]
mod tests {
    use super::{FACEPLATE_INSET, Faceplate, Finish, GAP, PanelLayout, SCALE};
    use crate::presentation::routing_sketch::{
        examples, instrument_file,
        model::{EditTarget, ModuleSettings},
    };
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, Shape};

    fn faceplate(diagram: &super::Diagram, layout: &PanelLayout, width: f32) -> Faceplate {
        let mut plate = None;
        egui::Context::default()
            .run_ui(egui::RawInput::default(), |ui| {
                plate = Some(Faceplate::new(diagram, layout, width, ui.painter()));
            })
            .textures_delta
            .clear();
        let Some(plate) = plate else {
            unreachable!("The egui frame lays out the faceplate");
        };
        plate
    }

    fn knob_center(bounds: Rect, column: u16, count: u16) -> Pos2 {
        super::PanelSlots::new(bounds).primary().center_top()
            + egui::vec2(
                ((f32::from(column) + 0.5) / f32::from(count) - 0.5) * bounds.width(),
                64.0 * SCALE
                    + (super::PanelSlots::new(bounds).primary().height() - 122.0 * SCALE) / 2.0,
            )
    }

    fn check_display_slot(frame: &egui::FullOutput, slot: Rect) {
        use crate::presentation::theme;

        assert!(
            frame.shapes.iter().any(|clipped| matches!(
                &clipped.shape,
                Shape::Rect(bezel) if bezel.fill == theme::KNOB_BASE
                    && (bezel.rect.min - slot.min).length() < 0.01
                    && (bezel.rect.max - slot.max).length() < 0.01
            )),
            "The LFO display must fill its entire slot"
        );
        assert!(
            frame.shapes.iter().any(|clipped| matches!(
                &clipped.shape,
                Shape::Rect(border) if border.stroke.color == theme::DISPLAY_BORDER
                    && border.stroke.width > 0.0
                    && border.corner_radius == egui::CornerRadius::same(theme::DISPLAY_RADIUS)
                    && border.rect.x_range() == slot.x_range()
                    && slot.contains_rect(border.rect)
            )),
            "The rounded gray frame must meet both module edges"
        );
    }

    #[test]
    fn syncussion_knobs_and_sweep_buttons_paint_in_their_fixed_slots() -> anyhow::Result<()> {
        use anyhow::Context as _;

        let mut patch = examples::syncussion();
        let layout = patch.panel.clone().context("Missing Syncussion layout")?;
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(3200.0, 1200.0));
        let plate = faceplate(&patch, &layout, screen.width());
        let context = egui::Context::default();
        let mut frame = context.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let painter = ui.painter().clone();
                plate.show_sections(
                    ui,
                    &mut patch,
                    &painter,
                    Pos2::ZERO,
                    Finish::default().device(),
                    super::PanelMode {
                        editing: false,
                        meters: super::ModuleMeters {
                            device: 0,
                            snapshot: &crate::playback::rack::mix::Meters::default(),
                        },
                    },
                );
            },
        );

        frame.textures_delta.clear();
        let controls = &plate.sections[0].controls;
        let centerline = knob_center(controls[0].bounds, 0, 4).y;
        for title in [
            "Percussion source 1",
            "Width 1",
            "Decay 1",
            "Pitch LFO 1",
            "Output 1",
        ] {
            let module = controls
                .iter()
                .find(|control| patch.node(control.module).title == title)
                .with_context(|| format!("Missing {title}"))?;
            let mut knobs = frame
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Circle(circle)
                        if circle.fill == crate::presentation::theme::KNOB_BASE
                            && module.bounds.contains(circle.center) =>
                    {
                        Some(circle.center)
                    }
                    _ => None,
                })
                .peekable();
            assert!(knobs.peek().is_some(), "Missing knobs in {title}");
            assert!(
                knobs.all(|center| (center.y - centerline).abs() < 0.01),
                "{title} drifted off the shared knob row"
            );

            if title == "Pitch LFO 1" {
                check_display_slot(&frame, super::PanelSlots::new(module.bounds).upper());
            }
        }

        let hold_title = "Sample & hold 1";
        let hold = controls
            .iter()
            .find(|control| patch.node(control.module).title == hold_title)
            .context("Missing Sample & hold panel")?;
        let header = super::PanelSlots::new(hold.bounds).header();
        assert!(
            frame.shapes.iter().any(|clipped| matches!(
                &clipped.shape,
                Shape::Text(text) if text.galley.text() == hold_title
                    && !text.galley.elided
                    && header.contains_rect(Rect::from_min_size(text.pos, text.galley.size()))
            )),
            "The shared header must fit and paint the full Sample & hold label"
        );

        let percussion = super::PanelSlots::new(controls[0].bounds);
        for (label, slot) in [
            ("A SINE", percussion.top_controls()),
            ("Sweep up", percussion.bottom_controls()),
        ] {
            assert!(
                frame.shapes.iter().any(|clipped| matches!(
                    &clipped.shape,
                    Shape::Text(text) if text.galley.text() == label
                        && percussion.control_content(slot).contains_rect(
                            Rect::from_min_size(text.pos, text.galley.size())
                        )
                )),
                "Missing {label} in its button strip"
            );
        }
        Ok(())
    }

    #[test]
    fn the_faceplate_keeps_both_voices_in_bounds_and_rebinds_after_deletion()
    -> Result<(), &'static str> {
        let mut patch = examples::xm_stack();
        for width in [544.0, 1096.0, 1920.0, 3200.0] {
            let plate = faceplate(&patch, &PanelLayout::generate(&patch), width);
            let [left, right] = plate.sections.as_slice() else {
                return Err("Expected both voices");
            };
            assert!((left.bounds.left() - FACEPLATE_INSET).abs() < f32::EPSILON);
            assert!((left.bounds.top() - GAP).abs() < f32::EPSILON);
            let last_row = left.bounds.bottom().max(right.bounds.bottom());
            assert!((plate.height - last_row - GAP).abs() < 0.001);
            assert!((right.bounds.right() - (width - FACEPLATE_INSET)).abs() < f32::EPSILON);
            if width < 600.0 {
                assert!(left.bounds.bottom() < right.bounds.top());
            } else {
                assert!(left.bounds.right() < right.bounds.left());
                assert!((left.bounds.top() - right.bounds.top()).abs() < f32::EPSILON);
            }
            for section in &plate.sections {
                assert_eq!(section.controls.len(), 9);
                for control in &section.controls {
                    assert!(control.bounds.right() <= width - FACEPLATE_INSET);
                    assert!(section.bounds.contains_rect(control.bounds));
                }
                for pair in section.controls.windows(2) {
                    let first = pair[0].bounds;
                    let second = pair[1].bounds;
                    if (first.top() - second.top()).abs() < f32::EPSILON {
                        assert!((first.bottom() - second.bottom()).abs() < 0.001);
                        assert!((second.left() - first.right() - GAP).abs() < 0.001);
                    } else {
                        assert!((second.top() - first.bottom() - GAP).abs() < 0.001);
                        assert!((first.right() - section.bounds.right()).abs() < 0.001);
                        assert!((second.left() - section.bounds.left()).abs() < 0.001);
                    }
                }
                let last = section.controls.last().ok_or("Missing module row")?;
                assert!((last.bounds.right() - section.bounds.right()).abs() < 0.001);
            }
        }
        let removed = patch
            .nodes()
            .position(|node| node.title == "XM 1 · Filter")
            .ok_or("Missing XM 1 filter")?;
        patch.panel = Some(PanelLayout::generate(&patch));
        patch.remove(EditTarget::Node(removed));
        let layout = patch.panel.as_ref().ok_or("Missing preserved layout")?;
        let plate = faceplate(&patch, layout, 1096.0);
        assert_eq!(plate.sections[0].controls.len(), 8);
        let filter = plate.sections[1]
            .controls
            .iter()
            .find(|control| patch.node_views[control.module].title == "XM 2 · Filter")
            .ok_or("Missing XM 2 filter on the faceplate")?;
        assert_eq!(patch.node(filter.module).title, "XM 2 · Filter");
        assert_eq!(
            PanelLayout::generate(&examples::starter()).sections.len(),
            1
        );
        Ok(())
    }

    #[test]
    fn a_faceplate_knob_edits_the_shared_patch_and_saves_only_its_own_voice() -> anyhow::Result<()>
    {
        let mut patch = examples::xm_stack();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(3200.0, 1600.0));
        let plate = faceplate(&patch, &PanelLayout::generate(&patch), screen.width());
        let filter = |section: usize| {
            plate.sections[section]
                .controls
                .iter()
                .find(|control| {
                    matches!(
                        patch.graph.modules[control.module],
                        ModuleSettings::Filter(_)
                    )
                })
                .ok_or_else(|| anyhow::anyhow!("Missing filter in voice {section}"))
        };
        let first = filter(0)?;
        let second = filter(1)?;
        let settings = |patch: &super::Diagram, index: usize| {
            let ModuleSettings::Filter(filter) = patch.graph.modules[index] else {
                unreachable!("The faceplate binding requires a filter");
            };
            filter.cutoff.to_bits()
        };
        let start = settings(&patch, first.module);
        let other = settings(&patch, second.module);

        let cursor = knob_center(first.bounds, 0, 3);
        let moved = cursor - egui::vec2(0.0, 42.0);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let context = egui::Context::default();
        for events in [
            vec![],
            vec![Event::PointerMoved(cursor), button(cursor, true)],
            vec![Event::PointerMoved(moved)],
            vec![button(moved, false)],
        ] {
            let mut frame = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let painter = ui.painter().clone();
                    plate.show_sections(
                        ui,
                        &mut patch,
                        &painter,
                        Pos2::ZERO,
                        Finish::default().device(),
                        super::PanelMode {
                            editing: false,
                            meters: super::ModuleMeters {
                                device: 0,
                                snapshot: &crate::playback::rack::mix::Meters::default(),
                            },
                        },
                    );
                },
            );
            frame.textures_delta.clear();
        }
        let changed = settings(&patch, first.module);
        assert_ne!(changed, start);
        assert_eq!(settings(&patch, second.module), other);

        let directory = tempfile::tempdir()?;
        let file = directory.path().join("edited.twi");
        instrument_file::save(&patch, &file)?;
        let loaded = instrument_file::load(&file)?;
        assert_eq!(settings(&loaded, first.module), changed);
        assert_eq!(settings(&loaded, second.module), other);
        Ok(())
    }
    #[test]
    fn poly_mod_amount_knobs_edit_and_save_the_two_source_cables() -> anyhow::Result<()> {
        use crate::instrument::ModuleKind;

        let mut patch = examples::pro_800();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1400.0, 1200.0));
        let plate = faceplate(&patch, &PanelLayout::generate(&patch), screen.width());
        let poly_mod = plate
            .sections
            .iter()
            .flat_map(|section| &section.controls)
            .find(|control| patch.node(control.module).title == "Poly-Mod")
            .ok_or_else(|| anyhow::anyhow!("Missing Poly-Mod panel"))?;
        let source_amounts = |diagram: &super::Diagram| -> Vec<u32> {
            diagram
                .graph
                .cables
                .iter()
                .filter(|cable| diagram.node(cable.target.node).kind() == ModuleKind::ControlMixer)
                .filter_map(|cable| cable.amount.as_ref().map(|amount| amount.value.to_bits()))
                .collect()
        };
        let original = source_amounts(&patch);
        assert_eq!(original, [0.65_f32.to_bits(), 0.4_f32.to_bits()]);

        let context = egui::Context::default();
        let draw = |patch: &mut super::Diagram, events| {
            let mut frame = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let painter = ui.painter().clone();
                    plate.show_sections(
                        ui,
                        patch,
                        &painter,
                        Pos2::ZERO,
                        Finish::default().device(),
                        super::PanelMode {
                            editing: false,
                            meters: super::ModuleMeters {
                                device: 0,
                                snapshot: &crate::playback::rack::mix::Meters::default(),
                            },
                        },
                    );
                },
            );
            frame.textures_delta.clear();
        };
        draw(&mut patch, vec![]);
        for column in [0_u16, 1] {
            let cursor = knob_center(poly_mod.bounds, column, 2);
            let moved = cursor + egui::vec2(0.0, if column == 0 { 75.0 } else { 16.0 });
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            for events in [
                vec![Event::PointerMoved(cursor), button(cursor, true)],
                vec![Event::PointerMoved(moved)],
                vec![button(moved, false)],
            ] {
                draw(&mut patch, events);
            }
            if column == 0 {
                assert_eq!(source_amounts(&patch)[1], original[1]);
            }
        }

        let updated = source_amounts(&patch);
        assert!(
            f32::from_bits(updated[0]) < 0.0,
            "The envelope amount can be negative"
        );
        assert!((0.0..0.4).contains(&f32::from_bits(updated[1])));
        for (before, after) in examples::pro_800()
            .graph
            .cables
            .iter()
            .zip(&patch.graph.cables)
        {
            if patch.node(after.target.node).kind() != ModuleKind::ControlMixer {
                assert!(before == after);
            }
        }
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("poly-mod.twi");
        instrument_file::save(&patch, &file)?;
        assert_eq!(source_amounts(&instrument_file::load(&file)?), updated);
        Ok(())
    }

    #[test]
    fn dragging_a_module_across_layers_saves_its_new_slot_and_keeps_the_cables()
    -> anyhow::Result<()> {
        use anyhow::Context as _;
        let mut patch = examples::xm_stack();
        let layout = PanelLayout::generate(&patch);
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0, 1600.0));
        let faceplate = faceplate(&patch, &layout, screen.width());
        let moving = &faceplate.sections[0].controls[0];
        let target = &faceplate.sections[1].controls[0];
        let pickup = moving.bounds.left_top() + egui::vec2(18.0, 10.0);
        let drop = target.bounds.left_top() + egui::vec2(18.0, 45.0);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let ctx = egui::Context::default();
        let route = |patch: &super::Diagram| {
            patch
                .graph
                .cables
                .iter()
                .map(|cable| (cable.source, cable.target))
                .collect::<Vec<_>>()
        };
        let original_wiring = route(&patch);
        patch.panel = Some(layout);
        for events in [
            vec![],
            vec![Event::PointerMoved(pickup), button(pickup, true)],
            vec![Event::PointerMoved(pickup + egui::vec2(8.0, 0.0))],
            vec![Event::PointerMoved(drop)],
            vec![button(drop, false)],
        ] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let painter = ui.painter().clone();
                    faceplate.show_sections(
                        ui,
                        &mut patch,
                        &painter,
                        Pos2::ZERO,
                        Finish::default().device(),
                        super::PanelMode {
                            editing: true,
                            meters: super::ModuleMeters {
                                device: 0,
                                snapshot: &crate::playback::rack::mix::Meters::default(),
                            },
                        },
                    );
                },
            );
            frame.textures_delta.clear();
        }

        let arrangement = patch.panel.as_ref().context("Missing arrangement")?;
        assert_eq!(
            arrangement.sections[1].modules[..2],
            [moving.module, target.module]
        );
        assert!(!arrangement.sections[0].modules.contains(&moving.module));

        let directory = tempfile::tempdir()?;
        let destination = directory.path().join("front-panel.twi");
        instrument_file::save(&patch, &destination)?;
        let restored = instrument_file::load(&destination)?;
        assert_eq!(restored.panel.as_ref(), Some(arrangement));
        assert_eq!(route(&restored), original_wiring);
        Ok(())
    }
}
