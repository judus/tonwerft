//! Bipolar modulation waveform and a phase-continuous, host-independent clock.

use crate::noise::Noise;
use std::f64::consts::TAU;

pub(crate) const MIN_RATE_HZ: f32 = 0.05;
pub(crate) const MAX_RATE_HZ: f32 = 20.0;
pub(crate) const WIDE_RATE_HZ: [f32; 2] = [0.4, 50.0];

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Shape {
    #[default]
    Sine,
    Triangle,
    Saw,
    Square,
    SampleHold,
    Noise,
}

impl Shape {
    #[cfg(feature = "desktop")]
    pub(crate) fn preview(self, turns: f64) -> f64 {
        match self {
            Self::SampleHold => {
                if turns < 1.0 {
                    -0.6
                } else {
                    0.73
                }
            }
            Self::Noise => {
                // Fixed trace for the shape preview. Playback uses a seeded generator.
                (turns * 471.0).sin() * (turns * 643.0).cos()
            }
            _ => self.sample(turns),
        }
    }

    fn sample(self, turns: f64) -> f64 {
        let cycle = turns.fract();
        match self {
            Self::Sine => (cycle * TAU).sin(),
            Self::Triangle => 1.0 - 4.0 * (cycle - 0.5).abs(),
            Self::Saw => 2.0 * cycle - 1.0,
            Self::Square => {
                if cycle < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Self::SampleHold | Self::Noise => unreachable!("Random shapes need a generator"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Settings {
    shape: Shape,
    rate_hz: f64,
    phase_turns: f64,
    depth: f64,
    pub(crate) shared: bool,
}

impl Settings {
    pub(crate) fn prepare(
        shape: Shape,
        rate_hz: f32,
        phase_turns: f32,
        depth: f32,
        shared: bool,
    ) -> Result<Self, &'static str> {
        if !(MIN_RATE_HZ..=WIDE_RATE_HZ[1]).contains(&rate_hz) {
            return Err("LFO rate must be finite and between 0.05 and 50 Hz");
        }
        if !(0.0..=1.0).contains(&phase_turns) || !(0.0..=1.0).contains(&depth) {
            return Err("LFO phase and depth must be finite and between 0 and 1");
        }
        Ok(Self {
            shape,
            rate_hz: f64::from(rate_hz),
            phase_turns: f64::from(phase_turns),
            depth: f64::from(depth),
            shared,
        })
    }

    pub(crate) fn gain(self, depth_offset: f64) -> f64 {
        (self.depth + depth_offset).clamp(0.0, 1.0)
    }
}

pub(crate) struct Lfo {
    phase: f64,
    hold: f64,
    hold_next: f64,
    random: Noise,
}

impl Lfo {
    pub(crate) fn new(seed: usize) -> Self {
        let mut random = Noise::new(seed);
        Self {
            phase: 0.0,
            hold: random.next_sample(),
            hold_next: random.next_sample(),
            random,
        }
    }

    pub(crate) fn next_sample(&mut self, settings: Settings, frame_seconds: f64) -> [f64; 2] {
        let turns = self.phase + settings.phase_turns;
        let held = if turns >= 1.0 {
            self.hold_next
        } else {
            self.hold
        };
        let sample = match settings.shape {
            Shape::SampleHold => held,
            Shape::Noise => self.random.next_sample(),
            shape => shape.sample(turns),
        };
        self.phase += settings.rate_hz * frame_seconds;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.hold = self.hold_next;
            self.hold_next = self.random.next_sample();
        }
        [sample, held]
    }
}

#[cfg(test)]
mod tests {
    use super::{Lfo, Settings, Shape};

    #[test]
    fn held_output_changes_only_at_the_shared_clock_rate() -> Result<(), &'static str> {
        let settings = Settings::prepare(Shape::Square, 4.0, 0.0, 1.0, true)?;
        let mut lfo = Lfo::new(1);
        let interval = 1.0 / 48_000.0;
        let [first, held] = lfo.next_sample(settings, interval);
        let mut changed_square = false;
        for _ in 1..11_990 {
            let [square, value] = lfo.next_sample(settings, interval);
            assert_eq!(held.to_bits(), value.to_bits());
            changed_square |= (square - first).abs() > 1.0;
        }
        assert!(changed_square);
        assert!(
            (0..25).any(|_| lfo.next_sample(settings, interval)[1].to_bits() != held.to_bits())
        );
        Ok(())
    }
}
