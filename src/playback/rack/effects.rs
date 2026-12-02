//! Prepared inserts keyed independently of their visual placement.

use crate::{
    effects::{Processor, Settings},
    generator::SampleRate,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Target {
    Channel(usize),
    Return,
    Master,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    processor: Option<Processor>,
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
                let processor =
                    (!existing).then(|| Processor::new(insert.settings, rate, insert.powered));
                Slot { insert, processor }
            })
            .collect();
        // The sort preserves the authored order within each channel's chain.
        slots.sort_by_key(|slot| slot.insert.target);
        Self { slots }
    }

    pub(super) fn replace(&mut self, mut next: Self) -> Self {
        for slot in &mut next.slots {
            if slot.processor.is_none() {
                let previous = self
                    .slots
                    .iter_mut()
                    .find(|old| slot.insert.same_processor(old.insert))
                    .unwrap_or_else(|| unreachable!("An existing insert must own its processor"));
                slot.processor = previous.processor.take();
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
                .map_or([0.0; 2], |slot| slot.processor().next_return(frame));
        }
        for slot in self.slots[start..]
            .iter_mut()
            .take_while(|slot| slot.insert.target == target)
        {
            frame = slot.processor().next_frame(frame);
        }
        frame
    }
}

impl Slot {
    fn processor(&mut self) -> &mut Processor {
        self.processor
            .as_mut()
            .unwrap_or_else(|| unreachable!("Active inserts are prepared"))
    }

    fn update(&mut self) {
        let Insert {
            settings, powered, ..
        } = self.insert;
        self.processor().update(settings, powered);
    }
}
