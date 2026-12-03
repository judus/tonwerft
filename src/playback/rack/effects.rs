//! Prepared inserts keyed independently of their visual placement.

use crate::{
    effects::{Kind, Processor, Settings},
    generator::SampleRate,
};

use super::mix::MeterTap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Target {
    Channel(usize),
    Return,
    Master,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Id {
    Module { device: usize, node: usize },
    Rack(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Insert {
    pub(crate) id: Id,
    pub(crate) target: Target,
    pub(crate) settings: Settings,
    pub(crate) powered: bool,
}

impl Insert {
    pub(crate) fn same_processor(self, other: Self) -> bool {
        self.id == other.id
            && self.target == other.target
            && self.settings.kind == other.settings.kind
    }
}

struct Slot {
    insert: Insert,
    active: Option<Active>,
}

struct Active {
    processor: Processor,
    reduction: Option<Reduction>,
}

struct Reduction {
    tap: MeterTap<1>,
    peak: f64,
}

#[derive(Default)]
pub(crate) struct EffectLayout {
    slots: Vec<Slot>,
}

impl EffectLayout {
    pub(crate) fn prepare(inserts: &[Insert], previous: &[Insert], rate: SampleRate) -> Self {
        let mut slots: Vec<_> = inserts
            .iter()
            .copied()
            .map(|insert| {
                let existing = previous.iter().any(|&old| insert.same_processor(old));
                let active = (!existing).then(|| Active::new(insert, rate));
                Slot { insert, active }
            })
            .collect();
        // The sort preserves the authored order within each channel's chain.
        slots.sort_by_key(|slot| slot.insert.target);
        Self { slots }
    }

    pub(crate) fn meters(&self) -> impl Iterator<Item = (Id, MeterTap<1>)> + '_ {
        self.slots.iter().filter_map(|slot| {
            let reduction = slot.active.as_ref()?.reduction.as_ref()?;
            Some((slot.insert.id, reduction.tap.clone()))
        })
    }

    pub(super) fn publish_meters(&mut self) {
        for slot in &mut self.slots {
            if let Some(reduction) = &mut slot.active().reduction {
                reduction.tap.publish([std::mem::take(&mut reduction.peak)]);
            }
        }
    }

    pub(super) fn replace(&mut self, mut next: Self) -> Self {
        for slot in &mut next.slots {
            if slot.active.is_none() {
                let previous = self
                    .slots
                    .iter_mut()
                    .find(|old| slot.insert.same_processor(old.insert))
                    .unwrap_or_else(|| unreachable!("An existing insert must own its processor"));
                slot.active = previous.active.take();
                slot.update();
            }
        }
        std::mem::replace(self, next)
    }

    pub(super) fn set(&mut self, insert: Insert) {
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.insert.id == insert.id)
            .unwrap_or_else(|| unreachable!("An insert must exist before its controls are edited"));
        slot.insert = insert;
        slot.update();
    }

    pub(super) fn process(&mut self, target: Target, mut frame: [f64; 2]) -> [f64; 2] {
        let start = self
            .slots
            .partition_point(|slot| slot.insert.target < target);
        if target == Target::Return {
            return self
                .slots
                .get_mut(start)
                .filter(|slot| slot.insert.target == Target::Return)
                .map_or([0.0; 2], |slot| slot.active().process(frame, true));
        }
        for slot in self.slots[start..]
            .iter_mut()
            .take_while(|slot| slot.insert.target == target)
        {
            frame = slot.active().process(frame, false);
        }
        frame
    }
}

impl Slot {
    fn active(&mut self) -> &mut Active {
        self.active
            .as_mut()
            .unwrap_or_else(|| unreachable!("Active inserts are prepared"))
    }

    fn update(&mut self) {
        let Insert {
            settings, powered, ..
        } = self.insert;
        self.active().processor.update(settings, powered);
    }
}

impl Active {
    fn new(insert: Insert, rate: SampleRate) -> Self {
        Self {
            processor: Processor::new(insert.settings, rate, insert.powered),
            reduction: (insert.settings.kind == Kind::Compressor).then(|| Reduction {
                tap: MeterTap::default(),
                peak: 0.0,
            }),
        }
    }

    fn process(&mut self, frame: [f64; 2], wet_only: bool) -> [f64; 2] {
        let output = if wet_only {
            self.processor.next_return(frame)
        } else {
            self.processor.next_frame(frame)
        };
        if let Some(reduction) = &mut self.reduction {
            reduction.peak = reduction.peak.max(self.processor.gain_reduction());
        }
        output
    }
}
