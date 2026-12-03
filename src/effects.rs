//! Stereo insert processors. Settings are independent of the host and presentation.

use crate::generator::SampleRate;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

mod chorus;
mod compressor;

use chorus::Chorus;
use compressor::Compressor;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Delay,
    Reverb,
    Chorus,
    Compressor,
}

#[cfg(feature = "desktop")]
impl Kind {
    pub(crate) const ALL: [Self; 4] = [Self::Delay, Self::Reverb, Self::Chorus, Self::Compressor];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    pub(crate) kind: Kind,
    pub(crate) knobs: [f32; 4],
}

impl Settings {
    #[cfg(feature = "desktop")]
    pub(crate) const fn new(kind: Kind) -> Self {
        let knobs = match kind {
            Kind::Delay => [0.16, 0.44, 0.33, 0.34],
            Kind::Reverb => [0.24, 0.12, 0.45, 0.32],
            Kind::Chorus => [0.49, 0.55, 0.78, 0.43],
            Kind::Compressor => [0.625, 0.46, 0.58, 0.43],
        };
        Self { kind, knobs }
    }

    pub(crate) fn validate(self) -> Result<Self, &'static str> {
        if self.knobs.iter().any(|value| !(0.0..=1.0).contains(value)) {
            return Err("Effect controls must be finite and between 0 and 1");
        }
        Ok(self)
    }

    pub(crate) fn delay_ms(value: f32) -> f32 {
        value.mul_add(1490.0, 10.0)
    }

    pub(crate) fn feedback(value: f32) -> f32 {
        0.86 * value
    }

    pub(crate) fn decay_seconds(value: f32) -> f32 {
        value.mul_add(7.75, 0.25)
    }

    pub(crate) fn predelay_ms(value: f32) -> f32 {
        150.0 * value
    }

    pub(crate) fn chorus_hz(value: f32) -> f32 {
        0.08 * 62.5_f32.powf(value)
    }

    pub(crate) fn chorus_depth_ms(value: f32) -> f32 {
        f32::from(chorus::MAX_DEPTH_MS) * value
    }

    pub(crate) fn threshold_db(value: f32) -> f32 {
        value.mul_add(48.0, -48.0)
    }

    pub(crate) fn ratio(value: f32) -> f32 {
        20.0_f32.powf(value)
    }

    pub(crate) fn attack_ms(value: f32) -> f32 {
        0.2 * 500.0_f32.powf(value)
    }

    pub(crate) fn release_ms(value: f32) -> f32 {
        15.0 * 80.0_f32.powf(value)
    }

    // Four processor-specific values followed by the smoothed wet or bypass level.
    fn controls(self, rate: SampleRate, powered: bool) -> [f64; 5] {
        let [first, second, third, fourth] = self.knobs;
        let hz = f64::from(rate.hz());
        let samples = |ms| f64::from(ms) * 0.001 * hz;
        let damping = f64::from(third) * 0.92;
        let envelope_speed = |ms| -(-1.0 / samples(ms)).exp_m1();
        let wet = if self.kind == Kind::Compressor {
            1.0
        } else {
            f64::from(fourth)
        };
        let [first, second, third, fourth] = match self.kind {
            Kind::Delay => [
                samples(Self::delay_ms(first)),
                f64::from(Self::feedback(second)),
                damping,
                0.0,
            ],
            Kind::Reverb => [
                samples(Self::predelay_ms(second)),
                0.001_f64.powf(0.038 / f64::from(Self::decay_seconds(first))),
                damping,
                0.0,
            ],
            Kind::Chorus => [
                f64::from(Self::chorus_hz(first)) * TAU / hz,
                samples(Self::chorus_depth_ms(second)),
                f64::from(third) * PI,
                0.0,
            ],
            Kind::Compressor => [
                f64::from(Self::threshold_db(first)),
                1.0 - f64::from(Self::ratio(second)).recip(),
                envelope_speed(Self::attack_ms(third)),
                envelope_speed(Self::release_ms(fourth)),
            ],
        };
        [
            first,
            second,
            third,
            fourth,
            if powered { wet } else { 0.0 },
        ]
    }
}

pub(crate) struct Processor {
    engine: Engine,
    #[cfg(feature = "desktop")]
    rate: SampleRate,
    smoothing: f64,
    current: [f64; 5],
    target: [f64; 5],
}

enum Engine {
    Delay(Comb),
    Reverb(Box<Room>),
    Chorus(Chorus),
    Compressor(Compressor),
}

impl Processor {
    pub(crate) fn new(settings: Settings, rate: SampleRate, powered: bool) -> Self {
        let hz = rate.hz();
        let engine = match settings.kind {
            Kind::Delay => Engine::Delay(Comb::new((3 * hz).div_ceil(2))),
            Kind::Reverb => Engine::Reverb(Box::new(Room::new(hz))),
            Kind::Chorus => Engine::Chorus(Chorus::new(hz)),
            Kind::Compressor => Engine::Compressor(Compressor::default()),
        };
        let controls = settings.controls(rate, powered);
        Self {
            engine,
            #[cfg(feature = "desktop")]
            rate,
            smoothing: 1.0 - (-1.0 / (0.02 * f64::from(hz))).exp(),
            current: controls,
            target: controls,
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn update(&mut self, settings: Settings, powered: bool) {
        self.target = settings.controls(self.rate, powered);
    }

    pub(crate) fn next_frame(&mut self, input: [f64; 2]) -> [f64; 2] {
        self.process(input, input)
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn next_return(&mut self, input: [f64; 2]) -> [f64; 2] {
        self.process(input, [0.0; 2])
    }

    fn process(&mut self, input: [f64; 2], dry: [f64; 2]) -> [f64; 2] {
        for (value, goal) in self.current.iter_mut().zip(self.target) {
            let difference = goal - *value;
            *value = if difference.abs() < 1.0e-10 {
                goal
            } else {
                self.smoothing.mul_add(difference, *value)
            };
        }
        let [first, second, third, fourth, mix] = self.current;
        let wet = match &mut self.engine {
            Engine::Delay(delay) => delay.next_frame(input, [first; 2], second, third),
            Engine::Reverb(room) => room.next_frame(input, first, second, third),
            Engine::Chorus(chorus) => chorus.next_frame(input, first, second, third),
            Engine::Compressor(compressor) => {
                compressor.next_frame(input, first, second, third, fourth)
            }
        };
        std::array::from_fn(|i| (wet[i] - dry[i]).mul_add(mix, dry[i]))
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn gain_reduction(&self) -> f64 {
        match &self.engine {
            Engine::Compressor(compressor) => (1.0 - compressor.gain) * self.current[4],
            _ => 0.0,
        }
    }

    pub(crate) fn reset(&mut self) {
        match &mut self.engine {
            Engine::Delay(delay) => delay.reset(),
            Engine::Reverb(room) => room.reset(),
            Engine::Chorus(chorus) => chorus.reset(),
            Engine::Compressor(compressor) => *compressor = Compressor::default(),
        }
    }
}

struct Ring {
    frames: Box<[[f64; 2]]>,
    write: usize,
}

impl Ring {
    fn new(maximum: u32) -> Self {
        Self {
            frames: vec![[0.0; 2]; maximum as usize + 2].into_boxed_slice(),
            write: 0,
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "Delay length is validated by the processor, and its buffer fits in u32."
    )]
    fn read(&self, channel: usize, delay: f64) -> f64 {
        let whole = delay as u32;
        let position = self.write + self.frames.len() - whole as usize;
        let older = self.frames[(position - 1) % self.frames.len()][channel];
        let recent = self.frames[position % self.frames.len()][channel];
        (older - recent).mul_add(delay - f64::from(whole), recent)
    }

    fn push(&mut self, frame: [f64; 2]) {
        self.frames[self.write] = frame;
        self.write = (self.write + 1) % self.frames.len();
    }

    fn reset(&mut self) {
        self.frames.fill([0.0; 2]);
        self.write = 0;
    }
}

struct Comb {
    line: Ring,
    filtered: [f64; 2],
}

impl Comb {
    fn new(maximum: u32) -> Self {
        Self {
            line: Ring::new(maximum),
            filtered: [0.0; 2],
        }
    }

    fn next_frame(
        &mut self,
        input: [f64; 2],
        time: [f64; 2],
        regen: f64,
        damping: f64,
    ) -> [f64; 2] {
        let wet = std::array::from_fn(|i| self.line.read(i, time[i]));
        for (smooth, delayed) in self.filtered.iter_mut().zip(wet) {
            *smooth = damping.mul_add(*smooth - delayed, delayed);
            if smooth.abs() < 1.0e-20 {
                *smooth = 0.0;
            }
        }
        self.line.push(std::array::from_fn(|i| {
            self.filtered[i].mul_add(regen, input[i])
        }));
        wet
    }

    fn reset(&mut self) {
        self.line.reset();
        self.filtered = [0.0; 2];
    }
}

struct Room {
    predelay: Ring,
    combs: [(Comb, [f64; 2]); 4],
    diffusers: [(Ring, [f64; 2]); 2],
}

impl Room {
    fn new(hz: u32) -> Self {
        let taps = |us: u32| {
            [us, us + 1130].map(|us| {
                u32::try_from(u64::from(hz) * u64::from(us) / 1_000_000)
                    .unwrap_or_else(|_| unreachable!("Reverb taps are shorter than a second"))
            })
        };
        Self {
            predelay: Ring::new((hz * 15).div_ceil(100)),
            combs: [29_700, 37_100, 41_100, 43_700].map(|us| {
                let taps = taps(us);
                (Comb::new(taps[1]), taps.map(f64::from))
            }),
            diffusers: [5_000, 1_700].map(|us| {
                let taps = taps(us);
                (Ring::new(taps[1]), taps.map(f64::from))
            }),
        }
    }

    fn next_frame(
        &mut self,
        input: [f64; 2],
        predelay: f64,
        feedback: f64,
        damping: f64,
    ) -> [f64; 2] {
        // For sub-sample pre-delay, blend between the current and previous sample.
        let delayed = std::array::from_fn(|i| {
            let tap = self.predelay.read(i, predelay.max(1.0));
            (tap - input[i]).mul_add(predelay.min(1.0), input[i])
        });
        self.predelay.push(input);
        let mut wet = [0.0; 2];
        for (comb, time) in &mut self.combs {
            let reflection = comb.next_frame(delayed, *time, feedback, damping);
            for (sum, sample) in wet.iter_mut().zip(reflection) {
                *sum += sample * 0.21;
            }
        }
        for (line, time) in &mut self.diffusers {
            let delayed: [f64; 2] = std::array::from_fn(|i| line.read(i, time[i]));
            let feed = std::array::from_fn(|i| 0.5_f64.mul_add(delayed[i], wet[i]));
            wet = std::array::from_fn(|i| (-0.5_f64).mul_add(feed[i], delayed[i]));
            line.push(feed);
        }
        wet
    }

    fn reset(&mut self) {
        self.predelay.reset();
        for (comb, _) in &mut self.combs {
            comb.reset();
        }
        for (line, _) in &mut self.diffusers {
            line.reset();
        }
    }
}
