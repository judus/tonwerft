//! One rack clock drives all arrangement tracks on the audio thread.

use crate::{
    generator::{Note, SampleRate},
    sequencer::{
        Clock, Position,
        arrangement::{Bank, Plan, TRACK_LIMIT},
    },
};

pub(crate) type Address = (usize, Note);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Playhead {
    pub(crate) bar: u32,
    pub(crate) step: u8,
}

#[derive(Clone, Copy, Default)]
struct TrackState {
    bank: Bank,
    latched: Option<Note>,
    sent: Option<Address>,
}

pub(super) struct Transport {
    clock: Clock,
    plan: Plan,
    tracks: [TrackState; TRACK_LIMIT],
    position: Option<Position>,
    bar: u32,
    dirty: bool,
}

impl Transport {
    pub(super) fn new(rate: SampleRate) -> Self {
        Self {
            clock: Clock::new(rate.hz()),
            plan: Plan::default(),
            tracks: [TrackState::default(); TRACK_LIMIT],
            position: None,
            bar: 0,
            dirty: false,
        }
    }

    pub(super) fn configure(&mut self, plan: &Plan) -> [Option<Address>; TRACK_LIMIT] {
        let mut previous = self.tracks;
        self.tracks.fill(TrackState::default());
        if self.plan.playing && plan.playing {
            for (next, state) in plan.tracks.iter().zip(&mut self.tracks) {
                let Some(track) = next else { continue };
                if let Some(index) = self
                    .plan
                    .tracks
                    .iter()
                    .position(|old| old.is_some_and(|old| old.id == track.id))
                {
                    *state = std::mem::take(&mut previous[index]);
                } else {
                    state.bank = track.bank(self.bar as usize);
                }
            }
        } else {
            self.clock.reset();
            self.position = None;
            self.bar = 0;
        }
        self.plan = *plan;
        self.dirty = true;
        previous.map(|state| state.sent)
    }

    pub(super) fn invalidate_destinations(&mut self) {
        self.dirty = true;
    }

    pub(super) fn forget_destination(&mut self, id: usize) {
        for state in &mut self.tracks {
            if state.sent.is_some_and(|(target, _)| target == id) {
                state.sent = None;
            }
        }
        self.invalidate_destinations();
    }

    pub(super) fn advance(&mut self) -> bool {
        if !self.plan.playing {
            return false;
        }
        let position = self.clock.next(self.plan.bpm);
        let dirty = std::mem::take(&mut self.dirty);
        if self.position == Some(position) {
            return dirty;
        }
        if self.position.is_none_or(|last| last.step != position.step) {
            if position.step == 0 {
                if self.position.is_some() {
                    self.bar = self.bar.wrapping_add(1);
                }
                for (track, state) in self.plan.tracks.iter().zip(&mut self.tracks) {
                    if let Some(track) = track {
                        state.bank = track.bank(self.bar as usize);
                    }
                }
            }
            for (track, state) in self.plan.tracks.iter().zip(&mut self.tracks) {
                state.latched = track
                    .and_then(|track| track.notes[state.bank as usize][usize::from(position.step)]);
            }
        }
        self.position = Some(position);
        true
    }

    pub(super) fn request(&self, index: usize) -> Option<Address> {
        self.position.filter(|position| position.gate)?;
        let track = self.plan.tracks[index]?;
        track.destination.zip(self.tracks[index].latched)
    }

    pub(super) fn sent(&mut self, index: usize) -> &mut Option<Address> {
        &mut self.tracks[index].sent
    }

    pub(super) fn playhead(&self) -> Option<Playhead> {
        self.position.map(|position| Playhead {
            bar: self.bar,
            step: position.step,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Bank, Playhead, SampleRate, Transport};
    use crate::sequencer::{
        NoteStep,
        arrangement::{Arrangement, Track, Voice},
    };

    #[test]
    fn both_tracks_share_step_boundaries_and_banks_only_change_on_a_new_bar()
    -> Result<(), &'static str> {
        let rate = SampleRate::new(48_000)?;
        let mut transport = Transport::new(rate);
        let mut drums = Track::new(0, Voice::Drum { note: 38 }, Some(8));
        drums.banks[0][0].enabled = true;
        drums.banks[0][15].enabled = true;
        let mut bass = Track::new(1, Voice::Melodic, Some(12));
        for (bank, note) in [(0, 36), (1, 43), (2, 48)] {
            bass.banks[bank][0] = NoteStep {
                note,
                enabled: true,
            };
            bass.banks[bank][15] = NoteStep {
                note,
                enabled: true,
            };
        }
        let mut song = Arrangement {
            bpm: 120,
            tracks: vec![drums, bass],
        };
        transport.configure(&song.plan(true)?);
        let pitch = |clock: &Transport, track| {
            clock
                .request(track)
                .map(|(device, note)| (device, note.number()))
        };
        for frame in 0..96_000 {
            if frame == 1_600 {
                song.tracks[1].selected = Bank::B;
                assert!(
                    transport
                        .configure(&song.plan(true)?)
                        .iter()
                        .all(Option::is_none)
                );
            }
            transport.advance();
            match frame {
                0 | 1_600 | 4_499 | 90_000 => {
                    assert_eq!(pitch(&transport, 0), Some((8, 38)));
                    assert_eq!(pitch(&transport, 1), Some((12, 36)));
                }
                4_500 | 6_000 | 94_500 => {
                    assert_eq!(pitch(&transport, 0), None);
                    assert_eq!(pitch(&transport, 1), None);
                }
                _ => {}
            }
        }
        transport.advance();
        assert_eq!(transport.playhead(), Some(Playhead { bar: 1, step: 0 }));
        assert_eq!(pitch(&transport, 1), Some((12, 43)));
        song.tracks[1].chain = vec![Bank::C, Bank::B];
        transport.configure(&song.plan(true)?);
        for _ in 0..96_000 {
            transport.advance();
        }
        assert_eq!(transport.playhead(), Some(Playhead { bar: 2, step: 0 }));
        assert_eq!(pitch(&transport, 1), Some((12, 48)));
        for _ in 0..96_000 {
            transport.advance();
        }
        assert_eq!(pitch(&transport, 1), Some((12, 43)));
        Ok(())
    }
}
