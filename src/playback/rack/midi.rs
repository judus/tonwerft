//! Note and pedal ownership for the rack's external keyboard.

use crate::{generator::Note, performance::WheelOverrides, playback::Edge};

#[derive(Clone, Copy)]
struct Held {
    note: Note,
    key_down: bool,
}

pub(super) struct MidiPerformance {
    pub(super) target: Option<usize>,
    pub(super) wheels: WheelOverrides,
    sustain: bool,
    held: [Option<Held>; 128],
}

impl Default for MidiPerformance {
    fn default() -> Self {
        Self {
            target: None,
            wheels: WheelOverrides::default(),
            sustain: false,
            held: [None; 128],
        }
    }
}

impl MidiPerformance {
    pub(super) fn note(&mut self, edge: Edge, retrigger: bool) -> [Option<Edge>; 2] {
        match edge {
            Edge::On(press) => {
                let entry = &mut self.held[usize::from(press.note.number())];
                if !retrigger && entry.is_some_and(|held| held.key_down) {
                    return [None; 2];
                }
                let previous = entry.replace(Held {
                    note: press.note,
                    key_down: true,
                });
                [previous.map(|held| Edge::Off(held.note)), Some(edge)]
            }
            Edge::Off(note) => {
                let entry = &mut self.held[usize::from(note.number())];
                if let Some(held) = entry {
                    if self.sustain {
                        held.key_down = false;
                    } else {
                        *entry = None;
                        return [Some(edge), None];
                    }
                }
                [None; 2]
            }
        }
    }

    pub(super) fn pedal(&mut self, down: bool) -> impl Iterator<Item = Note> + use<> {
        self.sustain = down;
        self.take_notes(|held| !down && !held.key_down)
            .into_iter()
            .flatten()
    }

    pub(super) fn release(&mut self) -> impl Iterator<Item = Note> + use<> {
        self.take_notes(|_| true).into_iter().flatten()
    }

    pub(super) fn unplug(&mut self) {
        self.sustain = false;
        self.wheels = WheelOverrides::default();
    }

    fn take_notes(&mut self, predicate: impl Fn(Held) -> bool) -> [Option<Note>; 128] {
        std::array::from_fn(|index| {
            let entry = &mut self.held[index];
            entry.filter(|held| predicate(*held))?;
            entry.take().map(|held| held.note)
        })
    }
}
