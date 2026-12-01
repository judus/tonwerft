//! Presentation geometry shared by saved cables, cable drags and canvas snapping.

use eframe::egui::{self, Painter, Pos2, Rect, Shape, Stroke};

pub(super) const GRID_STEP: f32 = 24.0;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum CableStyle {
    #[default]
    Curved,
    RightAngle,
}

#[derive(Clone, Copy, Default)]
pub(super) struct CanvasOptions {
    pub(super) cable_style: CableStyle,
    pub(super) snap_to_grid: bool,
}

pub(super) fn snap_node(position: Pos2, enabled: bool) -> Pos2 {
    if enabled {
        ((position.to_vec2() / GRID_STEP).round() * GRID_STEP).to_pos2()
    } else {
        position
    }
}

#[derive(Clone, Copy)]
pub(super) struct CanvasGeometry {
    pub(super) zoom: f32,
    pub(super) grid_origin: Pos2,
    pub(super) options: CanvasOptions,
}

#[derive(Clone, Copy)]
pub(super) struct CableEnd {
    pub(super) anchor: Pos2,
    pub(super) card: Rect,
}

pub(super) enum CablePath {
    Curve([Pos2; 4]),
    Segments(Vec<Pos2>),
}

impl CanvasGeometry {
    pub(super) fn grid_step(self) -> f32 {
        GRID_STEP * self.zoom
    }

    pub(super) fn cable(self, start: CableEnd, end: CableEnd) -> CablePath {
        let a = start.anchor;
        let b = end.anchor;
        if self.options.cable_style == CableStyle::Curved {
            let reach = ((b.x - a.x).abs() * 0.5).max(65.0 * self.zoom);
            let tangent = egui::vec2(reach, 0.0);
            return CablePath::Curve([a, a + tangent, b - tangent, b]);
        }

        if a.x <= b.x && (a.y - b.y).abs() <= f32::EPSILON {
            return CablePath::Segments(vec![a, b]);
        }
        let middle = f32::midpoint(a.x, b.x);
        let lane = self.grid_line(middle, self.grid_origin.x, f32::round);
        let margin = 4.0 * self.zoom;
        if lane > a.x + margin && lane < b.x - margin {
            return CablePath::Segments(vec![a, egui::pos2(lane, a.y), egui::pos2(lane, b.y), b]);
        }

        // Leave the output to the right and approach the input from the left,
        // using an aisle outside both modules when the gap has no usable lane.
        let clearance = self.grid_step();
        let exit = self.grid_line(a.x + clearance, self.grid_origin.x, f32::ceil);
        let entry = self.grid_line(b.x - clearance, self.grid_origin.x, f32::floor);
        let top = self.grid_line(
            start.card.top().min(end.card.top()) - clearance,
            self.grid_origin.y,
            f32::floor,
        );
        let bottom = self.grid_line(
            start.card.bottom().max(end.card.bottom()) + clearance,
            self.grid_origin.y,
            f32::ceil,
        );
        let aisle = if (a.y - top).abs() + (b.y - top).abs()
            <= (a.y - bottom).abs() + (b.y - bottom).abs()
        {
            top
        } else {
            bottom
        };
        CablePath::Segments(vec![
            a,
            egui::pos2(exit, a.y),
            egui::pos2(exit, aisle),
            egui::pos2(entry, aisle),
            egui::pos2(entry, b.y),
            b,
        ])
    }

    fn grid_line(self, value: f32, origin: f32, round: fn(f32) -> f32) -> f32 {
        if self.options.snap_to_grid {
            let step = self.grid_step();
            round((value - origin) / step).mul_add(step, origin)
        } else {
            value
        }
    }
}

impl CablePath {
    pub(super) fn paint(&self, painter: &Painter, stroke: Stroke) {
        let shape = match self {
            Self::Curve(points) => egui::epaint::CubicBezierShape::from_points_stroke(
                *points,
                false,
                egui::Color32::TRANSPARENT,
                stroke,
            )
            .into(),
            Self::Segments(points) => Shape::line(points.clone(), stroke),
        };
        painter.add(shape);
    }

    pub(super) fn distance(&self, pointer: Pos2) -> f32 {
        match self {
            Self::Curve(points) => {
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
                    closest = closest.min(segment_distance(previous, next, pointer));
                    previous = next;
                }
                closest
            }
            Self::Segments(points) => points
                .windows(2)
                .map(|pair| segment_distance(pair[0], pair[1], pointer))
                .fold(f32::INFINITY, f32::min),
        }
    }
}

fn segment_distance(start: Pos2, end: Pos2, pointer: Pos2) -> f32 {
    let segment = end - start;
    let length_squared = segment.length_sq();
    if length_squared == 0.0 {
        return pointer.distance(start);
    }
    let fraction = ((pointer - start).dot(segment) / length_squared).clamp(0.0, 1.0);
    pointer.distance(start + segment * fraction)
}

#[cfg(test)]
mod tests {
    use super::{CableEnd, CablePath, CableStyle, CanvasGeometry, CanvasOptions};
    use eframe::egui::{Rect, pos2};

    #[test]
    fn right_angle_bends_follow_the_same_grid_after_pan_and_zoom() {
        let mut view = CanvasGeometry {
            zoom: 0.75,
            grid_origin: pos2(10.0, 14.0),
            options: CanvasOptions {
                cable_style: CableStyle::RightAngle,
                snap_to_grid: true,
            },
        };
        let a = CableEnd {
            anchor: pos2(34.0, 46.0),
            card: Rect::from_min_max(pos2(12.0, 26.0), pos2(34.0, 60.0)),
        };
        let b = CableEnd {
            anchor: pos2(106.0, 126.0),
            card: Rect::from_min_max(pos2(106.0, 87.0), pos2(175.0, 146.0)),
        };
        let route = view.cable(a, b);
        assert!((route.distance(pos2(71.0, 100.0)) - 7.0).abs() < 0.01);
        let CablePath::Segments(points) = route else {
            unreachable!("The editor is using right-angle cables");
        };
        assert_eq!(
            points,
            [a.anchor, pos2(64.0, 46.0), pos2(64.0, 126.0), b.anchor]
        );

        view.options.snap_to_grid = false;
        let CablePath::Segments(points) = view.cable(a, b) else {
            unreachable!("Turning grid snap off keeps right-angle cables");
        };
        assert_eq!(
            points,
            [a.anchor, pos2(70.0, 46.0), pos2(70.0, 126.0), b.anchor]
        );
    }

    #[test]
    fn backwards_cables_leave_and_enter_on_the_jack_sides() {
        let view = CanvasGeometry {
            zoom: 0.75,
            grid_origin: pos2(10.0, 14.0),
            options: CanvasOptions {
                cable_style: CableStyle::RightAngle,
                snap_to_grid: true,
            },
        };
        let a = CableEnd {
            anchor: pos2(220.0, 134.0),
            card: Rect::from_min_max(pos2(156.0, 100.0), pos2(220.0, 220.0)),
        };
        let b = CableEnd {
            anchor: pos2(56.0, 132.0),
            card: Rect::from_min_max(pos2(56.0, 130.0), pos2(133.0, 260.0)),
        };
        let CablePath::Segments(points) = view.cable(a, b) else {
            unreachable!("The editor is using right-angle cables");
        };
        assert_eq!(
            points,
            [
                a.anchor,
                pos2(244.0, 134.0),
                pos2(244.0, 68.0),
                pos2(28.0, 68.0),
                pos2(28.0, 132.0),
                b.anchor,
            ]
        );
    }
}
