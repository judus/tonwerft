//! A triggered oscillator pair and noise source for synthesized percussion.

use crate::{noise::Noise, oscillator::semitone_ratio};
use std::f64::consts::TAU;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    #[default]
    Single,
    Fm,
    Pair,
    Dynamic,
    FmNoise,
    Noise,
}

impl Mode {
    #[cfg(feature = "desktop")]
    pub(crate) const ALL: [Self; 6] = [
        Self::Single,
        Self::Fm,
        Self::Pair,
        Self::Dynamic,
        Self::FmNoise,
        Self::Noise,
    ];

    #[cfg(all(feature = "desktop", target_os = "linux"))]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Single => "A · Single",
            Self::Fm => "B · FM",
            Self::Pair => "C · Pair",
            Self::Dynamic => "D · Dynamic",
            Self::FmNoise => "E · FM + noise",
            Self::Noise => "F · Noise",
        }
    }
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Direction {
    Up,
    Off,
    #[default]
    Down,
}

impl Direction {
    #[cfg(feature = "desktop")]
    pub(crate) const ALL: [Self; 3] = [Self::Up, Self::Off, Self::Down];

    #[cfg(feature = "desktop")]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Up => "Sweep up",
            Self::Off => "Sweep off",
            Self::Down => "Sweep down",
        }
    }

    fn offset(self, range: f64) -> f64 {
        match self {
            Self::Up => -range,
            Self::Off => 0.0,
            Self::Down => range,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    pub(crate) mode: Mode,
    pub(crate) direction: Direction,
    pub(crate) tune: f32,
    pub(crate) fine: f32,
    pub(crate) sweep_range: f32,
    pub(crate) sweep_time: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Single,
            direction: Direction::Down,
            tune: 0.2,
            fine: 0.5,
            sweep_range: 0.5,
            sweep_time: 0.55,
        }
    }
}

impl Settings {
    pub(crate) fn validate(self) -> Result<Self, &'static str> {
        if ![self.tune, self.fine, self.sweep_range, self.sweep_time]
            .into_iter()
            .all(|value| (0.0..=1.0).contains(&value))
        {
            return Err("Percussion source knob value outside 0–1");
        }
        Ok(self)
    }

    pub(crate) fn hz(self) -> f64 {
        24.0 * 64.0_f64.powf(f64::from(self.tune))
    }

    pub(crate) fn cents(self) -> f64 {
        f64::from(self.fine).mul_add(200.0, -100.0)
    }

    pub(crate) fn sweep_ms(self) -> f64 {
        3.0 * 160.0_f64.powf(f64::from(self.sweep_time))
    }

    pub(crate) fn semitones(self) -> f64 {
        36.0 * f64::from(self.sweep_range)
    }
}

pub(crate) struct Exciter {
    settings: Settings,
    rate: f64,
    phase: [f64; 3],
    strength: f64,
    sweep_phase: f64,
    sweep_offset: f64,
    retrigger_from: f64,
    retrigger_progress: f64,
    sweep_multiplier: f64,
    frequency: f64,
    noise: Noise,
}

impl Exciter {
    pub(crate) fn new(settings: Settings, rate: u32, seed: usize) -> Self {
        let mut source = Self {
            settings,
            rate: f64::from(rate),
            phase: [0.0; 3],
            strength: 0.0,
            sweep_phase: 0.0,
            sweep_offset: 0.0,
            retrigger_from: 0.0,
            retrigger_progress: 1.0,
            sweep_multiplier: 0.0,
            frequency: 0.0,
            noise: Noise::new(seed),
        };
        source.configure(settings);
        source
    }

    pub(crate) fn configure(&mut self, settings: Settings) {
        self.settings = settings;
        self.frequency = settings.hz() * semitone_ratio(settings.cents() / 100.0);
        let milliseconds = if settings.mode == Mode::Dynamic {
            38.0
        } else {
            settings.sweep_ms()
        };
        self.sweep_multiplier = (-4000.0 / (self.rate * milliseconds)).exp();
    }

    pub(crate) fn trigger(&mut self, strength: f64, from_silence: bool) {
        // Zero-phase starts are repeatable from silence. An audible tail must
        // keep its phase as the new sweep and amplitude attack begin.
        if from_silence {
            self.phase.fill(0.0);
        }
        self.retrigger_from = self.sweep_offset;
        self.retrigger_progress = if from_silence { 1.0 } else { 0.0 };
        self.strength = strength;
        self.sweep_phase = 1.0;
    }

    pub(crate) fn next_sample(&mut self, pitch_mod: f64) -> f64 {
        // D has its own trigger-strength circuit and bypasses the ordinary sweep.
        let offset = if self.settings.mode == Mode::Dynamic {
            -26.0 * self.strength
        } else {
            self.settings.direction.offset(self.settings.semitones())
        };
        let sweep = offset * self.sweep_phase;
        self.sweep_phase *= self.sweep_multiplier;
        // Bring the restarted pitch sweep in over one millisecond on active hits.
        // A fresh hit still starts at its full authored sweep offset.
        self.sweep_offset = if self.retrigger_progress < 1.0 {
            let t = self.retrigger_progress;
            let blend = t * t * (3.0 - 2.0 * t);
            self.retrigger_progress = (t + 1000.0 / self.rate).min(1.0);
            (sweep - self.retrigger_from).mul_add(blend, self.retrigger_from)
        } else {
            sweep
        };
        let hz = self.frequency * semitone_ratio(self.sweep_offset + pitch_mod);

        match self.settings.mode {
            Mode::Single => sine(&mut self.phase[0], hz, self.rate),
            Mode::Pair | Mode::Dynamic => {
                let a = sine(&mut self.phase[0], hz, self.rate);
                let b = sine(&mut self.phase[1], 1.51 * hz, self.rate);
                0.62_f64.mul_add(a, 0.38 * b)
            }
            Mode::Fm | Mode::FmNoise => {
                let modulator = sine(&mut self.phase[1], 2.74 * hz, self.rate);
                // Limit the modulation index as the carrier approaches Nyquist.
                // The operator pair uses the same linear frequency deviation in both modes.
                let deviation = (self.rate / (2.0 * hz) - 3.74).clamp(0.0, 0.82);
                let carrier = sine(
                    &mut self.phase[2],
                    hz * deviation.mul_add(modulator, 1.0),
                    self.rate,
                );
                if self.settings.mode == Mode::FmNoise {
                    0.52_f64.mul_add(carrier, 0.48 * self.noise.next_sample())
                } else {
                    carrier
                }
            }
            Mode::Noise => self.noise.next_sample(),
        }
    }
}

fn sine(phase: &mut f64, frequency: f64, rate: f64) -> f64 {
    let sample = (*phase * TAU).sin();
    *phase = (*phase + (frequency / rate).clamp(0.0, 0.45)).fract();
    sample
}

#[cfg(test)]
mod tests {
    use super::{Direction, Exciter, Mode, Settings};

    fn hit(settings: Settings, strength: f64) -> Vec<f64> {
        let mut source = Exciter::new(settings, 48_000, 0);
        source.trigger(strength, true);
        (0..4_800).map(|_| source.next_sample(0.0)).collect()
    }

    #[test]
    fn all_six_sources_are_bounded_and_sound_different() {
        let modes = [
            Mode::Single,
            Mode::Fm,
            Mode::Pair,
            Mode::Dynamic,
            Mode::FmNoise,
            Mode::Noise,
        ];
        let samples = modes.map(|mode| {
            hit(
                Settings {
                    mode,
                    ..Settings::default()
                },
                1.0,
            )
        });
        for (index, current) in samples.iter().enumerate() {
            assert!(current.iter().all(|sample| (-1.0..=1.0).contains(sample)));
            for earlier in &samples[..index] {
                let difference = current
                    .iter()
                    .zip(earlier)
                    .map(|(a, b)| (a - b).abs())
                    .sum::<f64>()
                    / 4_800.0;
                assert!(difference > 0.05);
            }
        }
    }

    #[test]
    fn dynamic_mode_follows_hit_strength_and_ignores_the_normal_sweep() {
        let settings = Settings {
            mode: Mode::Dynamic,
            ..Settings::default()
        };
        let hard = hit(settings, 1.0);
        let hard_with_controls_changed = hit(
            Settings {
                direction: Direction::Up,
                sweep_range: 1.0,
                sweep_time: 0.0,
                ..settings
            },
            1.0,
        );
        assert_eq!(hard, hard_with_controls_changed);
        let soft = hit(settings, 0.3);
        assert!(
            hard.iter()
                .zip(soft)
                .take(1400)
                .any(|(a, b)| (a - b).abs() > 0.4)
        );
    }
}
