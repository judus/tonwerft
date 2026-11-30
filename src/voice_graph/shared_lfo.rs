//! Instrument clocks for LFOs that share phase across voices and layers.

use super::{MAX_STAGES, Stage};
use crate::{
    generator::SampleRate,
    lfo::{Lfo, Settings},
};

pub(crate) trait LfoFrame {
    fn sample(&self, id: usize) -> Option<[f64; 2]>;
}

struct Clock {
    id: usize,
    settings: Settings,
    oscillator: Lfo,
    value: [f64; 2],
}

pub(crate) struct SharedLfos<const LAYERS: usize> {
    clocks: [[Option<Clock>; MAX_STAGES]; LAYERS],
    count: usize,
    frame_seconds: f64,
}

impl<const LAYERS: usize> SharedLfos<LAYERS> {
    pub(crate) fn new(rate: SampleRate) -> Self {
        Self {
            clocks: std::array::from_fn(|_| std::array::from_fn(|_| None)),
            count: 0,
            frame_seconds: f64::from(rate.hz()).recip(),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.clocks
            .iter_mut()
            .flatten()
            .for_each(|slot| *slot = None);
        self.count = 0;
    }

    pub(crate) fn configure<O: Copy, F: Copy>(
        &mut self,
        layers: [Option<&super::Plan<O, F>>; LAYERS],
    ) {
        let mut previous = std::mem::replace(
            &mut self.clocks,
            std::array::from_fn(|_| std::array::from_fn(|_| None)),
        );
        let old_count = std::mem::take(&mut self.count);
        for node in layers.into_iter().flatten().flat_map(super::Plan::nodes) {
            let Stage::Lfo { settings, .. } = node.stage else {
                continue;
            };
            if !settings.shared
                || self
                    .clocks
                    .iter()
                    .flatten()
                    .take(self.count)
                    .flatten()
                    .any(|clock| clock.id == node.id)
            {
                continue;
            }
            let clock = previous
                .iter_mut()
                .flatten()
                .take(old_count)
                .find(|slot| slot.as_ref().is_some_and(|clock| clock.id == node.id))
                .and_then(Option::take);
            let oscillator = clock.map_or_else(|| Lfo::new(node.id), |clock| clock.oscillator);
            self.clocks[self.count / MAX_STAGES][self.count % MAX_STAGES] = Some(Clock {
                id: node.id,
                settings,
                oscillator,
                value: [0.0; 2],
            });
            self.count += 1;
        }
    }

    pub(crate) fn advance(&mut self) {
        for clock in self.clocks.iter_mut().flatten().take(self.count).flatten() {
            clock.value = clock
                .oscillator
                .next_sample(clock.settings, self.frame_seconds);
        }
    }
}

impl<const LAYERS: usize> LfoFrame for SharedLfos<LAYERS> {
    fn sample(&self, id: usize) -> Option<[f64; 2]> {
        self.clocks
            .iter()
            .flatten()
            .take(self.count)
            .flatten()
            .find(|clock| clock.id == id)
            .map(|clock| clock.value)
    }
}

#[cfg(test)]
mod tests {
    use super::{LfoFrame, SampleRate, SharedLfos, Stage};
    use crate::{
        generator::Control,
        lfo::{Settings, Shape},
    };

    #[test]
    fn clock_spans_silent_frames_and_controls_keep_phase_across_recompiles()
    -> Result<(), &'static str> {
        let rate = SampleRate::new(48_000)?;
        let mut clocks = SharedLfos::<2>::new(rate);
        let mut control = Control::default();
        let shared_lfo = |rate| -> Result<_, &'static str> {
            Ok(Stage::Lfo {
                settings: Settings::prepare(Shape::Triangle, rate, 0.0, 1.0, true)?,
                depth: crate::voice_graph::ModulationMix::default(),
                wheels: crate::performance::Wheels::default(),
            })
        };
        control.graph.push(4, shared_lfo(1.0)?)?;
        clocks.configure([Some(&control.graph), Some(&control.graph)]);
        for _ in 0..12_001 {
            clocks.advance();
        }
        let sample = clocks.sample(4).ok_or("Missing clock")?[0];
        assert!(sample.abs() < 1e-8);
        control.graph = Control::default().graph;
        control.graph.push(4, shared_lfo(2.0)?)?;
        clocks.configure([None, Some(&control.graph)]);
        clocks.advance();
        let edited = clocks.sample(4).ok_or("Missing edited clock")?[0];
        assert!((edited - sample - 4.0 / 48_000.0).abs() < 1e-9);
        clocks.advance();
        assert!(
            (clocks.sample(4).ok_or("Missing edited clock")?[0] - edited - 8.0 / 48_000.0).abs()
                < 1e-9
        );
        Ok(())
    }
}
