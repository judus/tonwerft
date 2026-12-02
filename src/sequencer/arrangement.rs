//! Authored rack tracks and the bounded settings passed to its transport.

use crate::generator::Note;
use serde::{Deserialize, Serialize};

use super::{MAX_BPM, MIN_BPM, NoteStep, STEPS};

pub(crate) const TRACK_LIMIT: usize = 16;
pub(crate) const CHAIN_LIMIT: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Bank {
    #[default]
    A,
    B,
    C,
    D,
}

impl Bank {
    pub(crate) const ALL: [Self; 4] = [Self::A, Self::B, Self::C, Self::D];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Voice {
    Melodic,
    Drum { note: u8 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Track {
    pub(crate) id: usize,
    pub(crate) name: String,
    pub(crate) destination: Option<usize>,
    pub(crate) voice: Voice,
    pub(crate) banks: [[NoteStep; STEPS]; Bank::ALL.len()],
    pub(crate) selected: Bank,
    pub(crate) chain: Vec<Bank>,
}

impl Track {
    pub(crate) fn new(id: usize, voice: Voice, destination: Option<usize>) -> Self {
        let label = match voice {
            Voice::Melodic => "Melody",
            Voice::Drum { .. } => "Drums",
        };
        Self {
            id,
            name: format!("{label} {}", id + 1),
            destination,
            voice,
            banks: [[NoteStep {
                note: 36,
                enabled: false,
            }; STEPS]; Bank::ALL.len()],
            selected: Bank::A,
            chain: Vec::new(),
        }
    }

    fn compile(&self) -> Result<TrackPlan, &'static str> {
        if self.name.trim().is_empty() || self.name.chars().any(char::is_control) {
            return Err("Each rack track needs a name on one line");
        }
        if self.chain.len() > CHAIN_LIMIT {
            return Err("A rack track chain can contain at most 16 bars");
        }
        let drum = match self.voice {
            Voice::Melodic => None,
            Voice::Drum { note } => Some(Note::new(note)?),
        };
        let mut notes = [[None; STEPS]; Bank::ALL.len()];
        for (bank, pattern) in notes.iter_mut().zip(self.banks) {
            for (cell, step) in bank.iter_mut().zip(pattern) {
                let note = Note::new(step.note)?;
                if step.enabled {
                    *cell = drum.or(Some(note));
                }
            }
        }
        let mut chain = [None; CHAIN_LIMIT];
        for (cell, bank) in chain.iter_mut().zip(&self.chain) {
            *cell = Some(*bank);
        }
        Ok(TrackPlan {
            id: self.id,
            destination: self.destination,
            notes,
            selected: self.selected,
            chain,
            chain_len: self.chain.len(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Arrangement {
    pub(crate) bpm: u16,
    pub(crate) tracks: Vec<Track>,
}

impl Default for Arrangement {
    fn default() -> Self {
        Self {
            bpm: 120,
            tracks: Vec::new(),
        }
    }
}

impl Arrangement {
    pub(crate) fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub(crate) fn plan(&self, playing: bool) -> Result<Plan, &'static str> {
        if !(MIN_BPM..=MAX_BPM).contains(&self.bpm) {
            return Err("Rack tempo must be between 40 and 240 BPM");
        }
        if self.tracks.len() > TRACK_LIMIT {
            return Err("A rack can contain at most 16 sequencer tracks");
        }
        let mut tracks = [None; TRACK_LIMIT];
        for (index, track) in self.tracks.iter().enumerate() {
            if track.id >= TRACK_LIMIT {
                return Err("Rack sequencer track ID is out of range");
            }
            if self.tracks[..index]
                .iter()
                .any(|earlier| earlier.id == track.id)
            {
                return Err("Rack sequencer track IDs must be unique");
            }
            tracks[index] = Some(track.compile()?);
        }
        Ok(Plan {
            bpm: self.bpm,
            playing,
            tracks,
        })
    }

    pub(crate) fn remap(
        &self,
        resolve: impl Fn(usize) -> Option<usize>,
    ) -> Result<Self, &'static str> {
        let mut mapped = self.clone();
        for track in &mut mapped.tracks {
            if let Some(destination) = track.destination {
                track.destination = Some(
                    resolve(destination)
                        .ok_or("A sequencer track points to a missing rack instrument")?,
                );
            }
        }
        mapped.plan(false)?;
        Ok(mapped)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) bpm: u16,
    pub(crate) playing: bool,
    pub(crate) tracks: [Option<TrackPlan>; TRACK_LIMIT],
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            bpm: 120,
            playing: false,
            tracks: [None; TRACK_LIMIT],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrackPlan {
    pub(crate) id: usize,
    pub(crate) destination: Option<usize>,
    pub(crate) notes: [[Option<Note>; STEPS]; Bank::ALL.len()],
    selected: Bank,
    chain: [Option<Bank>; CHAIN_LIMIT],
    chain_len: usize,
}

impl TrackPlan {
    pub(crate) fn bank(self, bar: usize) -> Bank {
        if self.chain_len == 0 {
            self.selected
        } else {
            self.chain[bar % self.chain_len]
                .unwrap_or_else(|| unreachable!("The compiled chain has a bank for every bar"))
        }
    }
}
