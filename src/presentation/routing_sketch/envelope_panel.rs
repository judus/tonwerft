//! Editable ADSR diagram. The held interval is illustrative, not a running gate.

use crate::presentation::components::{ControlSurface, Knob};
use crate::{
    envelope::Curve,
    instrument::{EnvelopeParameters, controls::Parameter},
};
use eframe::egui::{self, Pos2, Rect};

const PREVIEW_HOLD_MS: f32 = 250.0;

impl EnvelopeParameters {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        surface: &ControlSurface<'_>,
        assignment: Option<&str>,
    ) -> bool {
        for (column, (parameter, label, active)) in (0_u16..).zip([
            (
                Parameter::EnvelopeCurve(Curve::Linear),
                "LINEAR",
                self.curve == Curve::Linear,
            ),
            (
                Parameter::EnvelopeCurve(Curve::Exponential),
                "EXP",
                self.curve == Curve::Exponential,
            ),
            (
                Parameter::EnvelopeFast,
                if self.fast { "FAST" } else { "SLOW" },
                self.fast,
            ),
            (
                Parameter::EnvelopeTrigger,
                if self.one_shot { "ONE-SHOT" } else { "GATED" },
                self.one_shot,
            ),
        ]) {
            let rect = surface.area(18.0 + f32::from(column) * 101.0, 72.0, 97.0, 28.0);
            if surface.choice(
                ui,
                surface.choice_slot(rect, column, 4),
                label,
                active,
                parameter,
            ) {
                match parameter {
                    Parameter::EnvelopeCurve(curve) => self.curve = curve,
                    Parameter::EnvelopeFast => self.fast = !self.fast,
                    Parameter::EnvelopeTrigger => self.one_shot = !self.one_shot,
                    _ => unreachable!("Only envelope choices are used in this panel"),
                }
            }
        }
        self.knobs(ui, surface);
        self.graph(surface);
        assignment.is_some_and(|label| surface.assignment(ui, label))
    }

    fn knobs(&mut self, ui: &mut egui::Ui, surface: &ControlSurface<'_>) {
        let defaults = Self::default();
        let count = if self.one_shot { 2 } else { 4 };
        let specs = [
            (
                0,
                Parameter::Attack,
                "ATTACK",
                format!("{:.0} ms", self.attack_ms()),
                defaults.attack,
            ),
            (
                1,
                Parameter::Decay,
                "DECAY",
                format!("{:.0} ms", self.decay_ms()),
                defaults.decay,
            ),
            (
                2,
                Parameter::Sustain,
                "SUSTAIN",
                format!("{:.0} %", self.sustain * 100.0),
                defaults.sustain,
            ),
            (
                3,
                Parameter::Release,
                "RELEASE",
                format!("{:.0} ms", self.release_ms()),
                defaults.release,
            ),
        ];
        for ((column, parameter, label, readout, default), value) in specs
            .into_iter()
            .zip([
                &mut self.attack,
                &mut self.decay,
                &mut self.sustain,
                &mut self.release,
            ])
            .take(usize::from(count))
        {
            let card = surface.knob_row(25.0 + f32::from(column) * 100.0, 90.0);
            Knob {
                parameter,
                label,
                readout,
                default,
                modulation: 0.0,
            }
            .show(ui, surface, surface.knob_slot(card, column, count), value);
        }
    }

    fn vertices(&self, plot: Rect) -> [Pos2; 5] {
        let attack = self.attack_ms();
        let decay = self.decay_ms();
        let release = if self.one_shot {
            0.0
        } else {
            self.release_ms()
        };
        let sustain = if self.one_shot { 0.0 } else { self.sustain };
        let hold = if self.one_shot { 0.0 } else { PREVIEW_HOLD_MS };
        let gate_off = attack + decay + hold;
        let duration = gate_off + release;
        let at = |ms: f32, level: f32| {
            egui::pos2(
                plot.left() + plot.width() * ms / duration,
                plot.bottom() - plot.height() * level,
            )
        };
        [
            at(0.0, 0.0),
            at(attack, 1.0),
            at(attack + decay, sustain),
            at(gate_off, sustain),
            at(duration, 0.0),
        ]
    }

    fn graph(&self, surface: &ControlSurface<'_>) {
        let display = surface.display(if self.one_shot {
            "ONE-SHOT / DECAY"
        } else {
            "ADSR / AUTO TIME SCALE"
        });
        let points = self.vertices(display.plot());
        if !self.one_shot {
            display.marker(points[3].x);
        }
        let mut trace = vec![points[0], points[1]];
        for (start, end) in [(1, 2), (3, 4)] {
            trace.push(points[start]);
            trace.extend((1_u16..=24).map(|step| {
                let t = f32::from(step) / 24.0;
                #[expect(clippy::cast_possible_truncation, reason = "Plot coordinates are f32")]
                let fraction = self.curve.progress(f64::from(t)) as f32;
                egui::pos2(
                    egui::lerp(points[start].x..=points[end].x, t),
                    egui::lerp(points[start].y..=points[end].y, fraction),
                )
            }));
        }
        display.trace(trace);
        for &point in &points[1..4] {
            display.point(point);
        }
        if !self.one_shot {
            display.footer("", "250 ms SUSTAIN HOLD / PREVIEW");
        }
    }
}
