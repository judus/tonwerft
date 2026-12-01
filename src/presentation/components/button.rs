use eframe::egui::{
    self, Atom, Button, Color32, IntoAtoms, Rect, Response, RichText, Shape, Stroke, StrokeKind,
    Ui, Vec2, Widget,
};

const RUBBER_CAP: Color32 = Color32::from_rgb(32, 36, 41);
const RUBBER_BASE: Color32 = Color32::from_rgb(15, 18, 21);
const BUTTON_RADIUS: u8 = 4;

#[must_use = "Add the button to a Ui"]
pub(in crate::presentation) struct RubberButton<'a> {
    native: Button<'a>,
    selected: bool,
}

impl RubberButton<'_> {
    pub(in crate::presentation) fn small(mut self) -> Self {
        self.native = self.native.small();
        self
    }

    pub(in crate::presentation) fn min_size(mut self, size: Vec2) -> Self {
        self.native = self.native.min_size(size);
        self
    }

    pub(in crate::presentation) fn selected(mut self, selected: bool) -> Self {
        self.native = self.native.selected(selected);
        self.selected = selected;
        self
    }
}

impl Widget for RubberButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        // Keep egui's layout, focus, and click handling. Reserve the layer below its label.
        let background = ui.painter().add(Shape::Noop);
        let response = self.native.ui(ui);
        if ui.is_rect_visible(response.rect) {
            ui.painter()
                .set(background, rubber_shape(ui, &response, self.selected));
        }
        response
    }
}

fn rubber_shape(ui: &Ui, response: &Response, selected: bool) -> Shape {
    let pressed = response.is_pointer_button_down_on();
    let accent = ui.visuals().selection.stroke.color;
    let base = if selected {
        RUBBER_CAP.lerp_to_gamma(accent, 0.20)
    } else {
        RUBBER_CAP
    };
    let face = if pressed {
        base.lerp_to_gamma(Color32::BLACK, 0.14)
    } else if response.hovered() {
        base.lerp_to_gamma(Color32::WHITE, 0.08)
    } else {
        base
    };
    let rect = response.rect;
    let cap = Rect::from_min_max(
        rect.min + egui::vec2(1.0, if pressed { 2.0 } else { 1.0 }),
        rect.max - egui::vec2(1.0, if pressed { 1.0 } else { 2.0 }),
    );
    let rim = if response.has_focus() {
        accent
    } else {
        face.lerp_to_gamma(Color32::WHITE, 0.095)
    };
    Shape::Vec(vec![
        Shape::rect_filled(rect, BUTTON_RADIUS, RUBBER_BASE),
        Shape::rect_filled(cap, BUTTON_RADIUS - 1, face),
        Shape::rect_stroke(
            cap,
            BUTTON_RADIUS - 1,
            Stroke::new(1.0, rim),
            StrokeKind::Inside,
        ),
    ])
}

pub(in crate::presentation) fn button<'a>(label: impl IntoAtoms<'a>) -> RubberButton<'a> {
    RubberButton {
        native: Button::new(label)
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE),
        selected: false,
    }
}

pub(in crate::presentation) fn control_button(label: &str, font_size: f32) -> RubberButton<'_> {
    button(RichText::new(label).monospace().size(font_size))
}

#[derive(Clone, Copy)]
pub(in crate::presentation) enum ButtonIcon {
    Keyboard,
    Power,
    Settings,
    Pencil,
    Reset,
    Play,
    Stop,
    Save,
    Close,
    ModuleGraph,
    FrontPanel,
}

pub(in crate::presentation) fn icon_button(icon: ButtonIcon) -> RubberButton<'static> {
    button(Atom::paint(Vec2::splat(16.0), move |ui, args| {
        let center = args.rect.center();
        let color = args.fallback_text_color;
        let painter = ui.painter();
        let stroke = Stroke::new(1.5, color);
        match icon {
            ButtonIcon::Keyboard => {
                let keys = Rect::from_center_size(center, egui::vec2(15.0, 11.0));
                painter.rect_stroke(keys, 1, stroke, StrokeKind::Inside);
                for x in [center.x - 2.5, center.x + 2.5] {
                    painter.vline(x, keys.y_range(), Stroke::new(1.0, color));
                    painter.vline(x, keys.top()..=center.y + 0.5, Stroke::new(2.5, color));
                }
            }
            ButtonIcon::Power => {
                let points = (0_u16..=20)
                    .map(|step| {
                        let angle = -1.0 + f32::from(step) * 5.1 / 20.0;
                        center + Vec2::angled(angle) * 5.6
                    })
                    .collect();
                painter.add(Shape::line(points, stroke));
                painter.line_segment(
                    [center - egui::vec2(0.0, 7.0), center - egui::vec2(0.0, 1.4)],
                    stroke,
                );
            }
            ButtonIcon::Settings => {
                let points = (0_u16..8)
                    .flat_map(|tooth| {
                        [(0.0, 5.0), (0.2, 6.7), (0.55, 6.7), (0.75, 5.0)].map(
                            |(offset, radius)| {
                                let angle =
                                    (f32::from(tooth) + offset) * std::f32::consts::TAU / 8.0;
                                center + Vec2::angled(angle) * radius
                            },
                        )
                    })
                    .collect();
                painter.add(Shape::closed_line(points, Stroke::new(1.2, color)));
                painter.circle_stroke(center, 2.0, Stroke::new(1.2, color));
            }
            ButtonIcon::Pencil => {
                let points = [
                    (-6.0, 6.0),
                    (-4.9, 1.8),
                    (3.7, -6.8),
                    (6.8, -3.7),
                    (-1.8, 4.9),
                ]
                .map(|(x, y)| center + egui::vec2(x, y));
                painter.add(Shape::closed_line(points.into(), stroke));
                painter.line_segment(
                    [
                        center + egui::vec2(1.6, -4.7),
                        center + egui::vec2(4.7, -1.6),
                    ],
                    stroke,
                );
            }
            ButtonIcon::Reset => {
                let points = (0_u16..=20)
                    .map(|step| {
                        let angle = -2.55 + f32::from(step) * 5.1 / 20.0;
                        center + Vec2::angled(angle) * 5.5
                    })
                    .collect();
                painter.add(Shape::line(points, stroke));
                painter.add(Shape::line(
                    [(-1.0, -3.0), (-5.0, -3.0), (-5.0, -7.0)]
                        .map(|(x, y)| center + egui::vec2(x, y))
                        .into(),
                    stroke,
                ));
            }
            ButtonIcon::Play => {
                painter.add(Shape::convex_polygon(
                    vec![
                        center + egui::vec2(-3.8, -5.5),
                        center + egui::vec2(5.5, 0.0),
                        center + egui::vec2(-3.8, 5.5),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
            ButtonIcon::Stop => {
                painter.rect_filled(Rect::from_center_size(center, Vec2::splat(9.0)), 1, color);
            }
            icon @ (ButtonIcon::Save
            | ButtonIcon::Close
            | ButtonIcon::ModuleGraph
            | ButtonIcon::FrontPanel) => {
                paint_editor_icon(painter, center, stroke, icon);
            }
        }
    }))
}

fn paint_editor_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    stroke: Stroke,
    icon: ButtonIcon,
) {
    let at = |x, y| center + egui::vec2(x, y);
    let bounds = |left, top, right, bottom| Rect::from_min_max(at(left, top), at(right, bottom));
    match icon {
        ButtonIcon::Save => {
            painter.add(Shape::closed_line(
                vec![
                    at(-6.5, -6.5),
                    at(3.6, -6.5),
                    at(6.5, -3.6),
                    at(6.5, 6.5),
                    at(-6.5, 6.5),
                ],
                stroke,
            ));
            painter.rect_stroke(bounds(-3.6, 0.3, 3.6, 6.4), 0, stroke, StrokeKind::Inside);
            painter.line_segment([at(0.0, -6.0), at(0.0, -2.8)], stroke);
        }
        ButtonIcon::Close => {
            painter.line_segment([at(-4.8, -4.8), at(4.8, 4.8)], stroke);
            painter.line_segment([at(-4.8, 4.8), at(4.8, -4.8)], stroke);
        }
        ButtonIcon::ModuleGraph => {
            painter.rect_stroke(
                bounds(-7.0, -6.0, -1.0, -0.5),
                1,
                stroke,
                StrokeKind::Inside,
            );
            painter.rect_stroke(bounds(1.0, 0.5, 7.0, 6.0), 1, stroke, StrokeKind::Inside);
            painter.line_segment([at(-1.0, -2.0), at(1.0, 2.0)], stroke);
        }
        ButtonIcon::FrontPanel => {
            painter.rect_stroke(bounds(-7.0, -5.5, 7.0, 5.5), 1, stroke, StrokeKind::Inside);
            painter.line_segment([at(-6.0, -2.1), at(6.0, -2.1)], stroke);
            for x in [-3.5, 0.0, 3.5] {
                painter.circle_filled(at(x, 1.7), 0.9, stroke.color);
            }
        }
        _ => unreachable!("Only editor icons use this renderer"),
    }
}

/// Places the same native button in a zoomed canvas without advancing its layout.
pub(super) fn place_button(
    ui: &mut Ui,
    rect: Rect,
    scale: f32,
    mut widget: RubberButton<'_>,
) -> Response {
    ui.place(rect, |ui: &mut Ui| {
        ui.spacing_mut().button_padding *= scale;
        widget.native = widget.native.small().truncate();
        ui.add(widget)
    })
}
