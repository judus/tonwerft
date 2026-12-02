//! Note transitions shared by input adapters and the sample-clocked sequencer.

use crate::{generator::Note, performance::Velocity};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    On(Press),
    Off(Note),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Press {
    pub(crate) note: Note,
    pub(crate) velocity: Velocity,
}

impl Edge {
    pub(crate) fn press(note: Note) -> Self {
        Self::with_velocity(note, Velocity::default())
    }

    pub(crate) fn with_velocity(note: Note, velocity: Velocity) -> Self {
        Self::On(Press { note, velocity })
    }
}

/// Retains the first available render frame and the original event order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TimedNote {
    pub(crate) frame: u64,
    pub(crate) edge: Edge,
}

impl TimedNote {
    pub(crate) const fn new(frame: u64, edge: Edge) -> Self {
        Self { frame, edge }
    }
}

/// Each input owner pairs its own on/off events. Multiple owners may hold the same pitch.
pub(super) struct HeldNotes {
    counts: [usize; 128],
    velocities: [Velocity; 128],
    oldest_first: Vec<Note>,
}

impl Default for HeldNotes {
    fn default() -> Self {
        Self {
            counts: [0; 128],
            velocities: [Velocity::default(); 128],
            oldest_first: Vec::with_capacity(128),
        }
    }
}

impl HeldNotes {
    pub(super) fn apply(&mut self, edge: Edge) {
        match edge {
            Edge::On(Press { note, velocity }) => {
                let index = usize::from(note.number());
                let count = &mut self.counts[index];
                if *count == 0 {
                    self.velocities[index] = velocity;
                } else {
                    self.oldest_first.retain(|&held| held != note);
                }
                *count += 1;
                self.oldest_first.push(note);
            }
            Edge::Off(note) => {
                let count = &mut self.counts[usize::from(note.number())];
                if *count != 0 {
                    *count -= 1;
                    if *count == 0 {
                        self.oldest_first.retain(|&held| held != note);
                    }
                }
            }
        }
    }

    pub(super) fn prioritize(&mut self, note: Note) {
        self.oldest_first.retain(|&held| held != note);
        self.oldest_first.push(note);
    }

    pub(super) fn clear(&mut self) {
        self.oldest_first.clear();
        self.counts.fill(0);
    }

    pub(super) fn update_velocity(&mut self, press: Press) {
        self.velocities[usize::from(press.note.number())] = press.velocity;
    }

    pub(super) fn velocity(&self, note: Note) -> Velocity {
        self.velocities[usize::from(note.number())]
    }

    pub(super) fn ordered(&self) -> &[Note] {
        &self.oldest_first
    }
}
