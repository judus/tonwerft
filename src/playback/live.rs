//! Allocation and mixing of independently articulated keyboard voices.

use super::{HeldNotes, LayerSet};
use crate::{
    generator::{Control, Note, SampleRate, SoundGenerator},
    voice_graph::SharedLfos,
};

const MAX_VOICES: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VoiceCount(u8);

impl VoiceCount {
    pub(crate) const RANGE: std::ops::RangeInclusive<u8> = 1..=MAX_VOICES;

    pub(crate) fn new(count: u8) -> Result<Self, &'static str> {
        if !Self::RANGE.contains(&count) {
            return Err("Voice count must be between 1 and 16");
        }
        Ok(Self(count))
    }

    pub(crate) const fn get(self) -> u8 {
        self.0
    }
}

impl Default for VoiceCount {
    fn default() -> Self {
        Self(8)
    }
}
// Nineteen mapped computer keys and one pointer-played key.
pub(crate) const LIVE_KEYS: usize = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum KeyboardMode {
    #[default]
    Stack,
    Split,
    Pads,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum NotePriority {
    Lowest,
    Highest,
    #[default]
    Latest,
}

impl NotePriority {
    fn choose(self, notes: &[Note]) -> Option<Note> {
        match self {
            Self::Lowest => notes.iter().copied().min_by_key(|note| note.number()),
            Self::Highest => notes.iter().copied().max_by_key(|note| note.number()),
            Self::Latest => notes.last().copied(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyboardLayout {
    pub(crate) mode: KeyboardMode,
    pub(crate) split_at: u8,
    pub(crate) unison: bool,
    pub(crate) spread: bool,
    pub(crate) detune: u8,
    pub(crate) priority: NotePriority,
    #[serde(default = "default_pads")]
    pub(crate) pad_notes: [u8; 2],
}

const fn default_pads() -> [u8; 2] {
    [36, 38]
}

impl Default for KeyboardLayout {
    fn default() -> Self {
        Self {
            mode: KeyboardMode::Stack,
            split_at: 60,
            unison: false,
            spread: false,
            detune: 12,
            priority: NotePriority::Latest,
            pad_notes: default_pads(),
        }
    }
}

impl KeyboardLayout {
    pub(crate) const DETUNE_RANGE: std::ops::RangeInclusive<u8> = 0..=50;
    pub(crate) const SPLIT_RANGE: std::ops::RangeInclusive<u8> = 49..=71;

    pub(crate) fn validate(self) -> Result<(), &'static str> {
        if !Self::SPLIT_RANGE.contains(&self.split_at) {
            return Err("Split point must be between C#3 and B4");
        }
        if self.pad_notes[0] == self.pad_notes[1] || self.pad_notes.iter().any(|&note| note > 127) {
            return Err("Drum pads require two distinct MIDI notes");
        }
        if !Self::DETUNE_RANGE.contains(&self.detune) {
            return Err("Voice detune must be between 0 and 50 cents");
        }
        Ok(())
    }

    pub(crate) const fn active_pads(self) -> Option<[u8; 2]> {
        match self.mode {
            KeyboardMode::Pads => Some(self.pad_notes),
            _ => None,
        }
    }

    pub(crate) fn plays(self, layer: usize, note: Note) -> bool {
        match (self.mode, layer) {
            (KeyboardMode::Split, 0) => note.number() < self.split_at,
            (KeyboardMode::Split, 1) => note.number() >= self.split_at,
            (KeyboardMode::Pads, slot) => self.pad_notes.get(slot) == Some(&note.number()),
            _ => true,
        }
    }
}
const POLY_GAIN: f64 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Voicing<N> {
    #[default]
    Mono,
    Poly(VoiceCount, [Option<N>; LIVE_KEYS]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LiveControl {
    pub(crate) layers: LayerSet<Control>,
    pub(crate) keyboard: KeyboardLayout,
    pub(crate) voicing: Voicing<Note>,
}

impl Default for LiveControl {
    fn default() -> Self {
        Self {
            layers: super::one_layer(Control::default()),
            keyboard: KeyboardLayout::default(),
            voicing: Voicing::Mono,
        }
    }
}

struct Slot {
    layers: [Box<SoundGenerator>; super::STEREO_INPUTS],
    note: Option<Note>,
}

impl Slot {
    fn apply(&mut self, control: &LiveControl, held: &HeldNotes, tune: f64) {
        let layout = control.keyboard;
        for (index, (voice, layer)) in self.layers.iter_mut().zip(&control.layers).enumerate() {
            if let Some(control) = layer {
                let note = self.note.filter(|&note| layout.plays(index, note));
                voice.apply_tuned(
                    &Control {
                        note,
                        velocity: note.map_or_else(crate::performance::Velocity::default, |note| {
                            held.velocity(note)
                        }),
                        ..*control
                    },
                    tune,
                );
            } else {
                voice.release();
            }
        }
    }

    fn is_idle(&self) -> bool {
        self.layers.iter().all(|voice| voice.is_idle())
    }

    fn reset(&mut self) {
        self.note = None;
        for voice in &mut self.layers {
            voice.reset();
        }
    }

    fn release(&mut self) {
        self.note = None;
        for voice in &mut self.layers {
            voice.release();
        }
    }

    fn next_frame(
        &mut self,
        advance_idle: bool,
        lfos: &SharedLfos<{ super::STEREO_INPUTS }>,
    ) -> [f64; 2] {
        let (mut left, mut right) = (0.0, 0.0);
        for voice in &mut self.layers {
            if advance_idle || !voice.is_idle() {
                let [a, b] = voice.next_frame_with_lfos(Some(lfos));
                left += a;
                right += b;
            }
        }
        [left, right]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Allocation {
    Mono,
    Poly,
    Unison(VoiceCount),
    Pads,
}

pub(super) struct LiveVoices {
    slots: [Slot; MAX_VOICES as usize],
    allocation: Allocation,
    lfos: SharedLfos<{ super::STEREO_INPUTS }>,
}

impl LiveVoices {
    pub(super) fn new(rate: SampleRate) -> Self {
        Self {
            slots: std::array::from_fn(|_| Slot {
                layers: std::array::from_fn(|_| Box::new(SoundGenerator::new(rate))),
                note: None,
            }),
            allocation: Allocation::Mono,
            lfos: SharedLfos::new(rate),
        }
    }

    pub(super) fn apply(&mut self, control: &LiveControl, held: &HeldNotes) {
        let allocation = match (control.keyboard.active_pads(), control.voicing) {
            (Some(_), _) => Allocation::Pads,
            (None, Voicing::Mono) => Allocation::Mono,
            (None, Voicing::Poly(count, _)) if control.keyboard.unison => Allocation::Unison(count),
            (None, Voicing::Poly(..)) => Allocation::Poly,
        };
        if self.allocation != allocation {
            for slot in &mut self.slots {
                slot.reset();
            }
            self.allocation = allocation;
        }
        self.lfos.configure(
            control
                .layers
                .each_ref()
                .map(|layer| layer.as_ref().map(|layer| &layer.graph)),
        );

        match (allocation, control.voicing) {
            (Allocation::Pads, _) => {
                for (slot, pitch) in self.slots.iter_mut().zip(control.keyboard.pad_notes) {
                    slot.note = held
                        .ordered()
                        .iter()
                        .copied()
                        .find(|note| note.number() == pitch);
                    slot.apply(control, held, 1.0);
                }
            }
            (Allocation::Mono, _) => {
                let slot = &mut self.slots[0];
                slot.note = control.keyboard.priority.choose(held.ordered());
                slot.apply(control, held, 1.0);
            }
            (Allocation::Unison(count), _) => self.unison(count, control, held),
            (Allocation::Poly, Voicing::Poly(limit, notes)) => {
                self.allocate(limit, &notes, control, held);
            }
            _ => unreachable!("Voice allocation follows the prepared keyboard mode"),
        }
    }

    fn unison(&mut self, count: VoiceCount, control: &LiveControl, held: &HeldNotes) {
        let note = control.keyboard.priority.choose(held.ordered());
        for (index, slot) in (0_u8..).zip(&mut self.slots[..usize::from(count.get())]) {
            slot.note = note;
            slot.apply(
                control,
                held,
                voice_tuning(index, count, control.keyboard.detune),
            );
        }
    }

    fn allocate(
        &mut self,
        count: VoiceCount,
        notes: &[Option<Note>; LIVE_KEYS],
        control: &LiveControl,
        performance: &HeldNotes,
    ) {
        let limit = usize::from(count.get());
        // Reserve the newest held notes first. Release tails share the same budget.
        let mut held = notes.iter().rev().flatten().copied().take(limit);
        let chosen: [Option<Note>; LIVE_KEYS] = std::array::from_fn(|_| held.next());
        let mut tail_budget = limit - chosen.iter().flatten().count();
        for slot in &mut self.slots {
            if !chosen.contains(&slot.note) {
                slot.note = None;
            }
            if slot.note.is_none() && !slot.is_idle() {
                if tail_budget == 0 {
                    slot.reset();
                } else {
                    tail_budget -= 1;
                }
            }
        }
        for note in chosen.into_iter().rev().flatten() {
            if self.slots.iter().any(|slot| slot.note == Some(note)) {
                continue;
            }
            let free = self
                .slots
                .iter_mut()
                .find(|slot| slot.note.is_none() && slot.is_idle());
            let Some(slot) = free else {
                unreachable!("Every selected note has a voice slot");
            };
            slot.note = Some(note);
        }
        for (index, slot) in (0_u8..).zip(&mut self.slots) {
            if slot.note.is_some() || !slot.is_idle() {
                let tuning = if control.keyboard.spread {
                    poly_spread(index, control.keyboard.detune)
                } else {
                    1.0
                };
                slot.apply(control, performance, tuning);
            }
        }
    }

    pub(super) fn retrigger_pad(&mut self, note: Note) {
        if let Some(slot) = self.slots[..2]
            .iter_mut()
            .find(|slot| slot.note == Some(note))
        {
            slot.release();
        }
    }

    pub(super) fn reset(&mut self) {
        self.lfos.clear();
        for slot in &mut self.slots {
            slot.reset();
        }
    }

    pub(super) fn release(&mut self) {
        for slot in &mut self.slots {
            slot.release();
        }
    }

    pub(super) fn next_frame(&mut self) -> [f64; 2] {
        self.lfos.advance();
        if self.allocation == Allocation::Mono {
            return self.slots[0].next_frame(true, &self.lfos);
        }
        let (mut left, mut right) = (0.0, 0.0);
        for slot in &mut self.slots {
            if !slot.is_idle() {
                let [a, b] = slot.next_frame(false, &self.lfos);
                left += a;
                right += b;
            }
        }
        let gain = match self.allocation {
            Allocation::Unison(count) => f64::from(count.get()).recip(),
            _ => POLY_GAIN,
        };
        [left * gain, right * gain]
    }
}

fn voice_tuning(index: u8, count: VoiceCount, cents: u8) -> f64 {
    let position = f64::from(index) / f64::from(count.get().saturating_sub(1).max(1));
    let semitones = position.mul_add(2.0, -1.0) * f64::from(cents) / 100.0;
    crate::oscillator::semitone_ratio(semitones)
}

fn poly_spread(index: u8, cents: u8) -> f64 {
    let sign = if index.is_multiple_of(2) { -1.0 } else { 1.0 };
    let semitones = sign * f64::from(cents) / (100.0 * f64::from(index / 2 + 1));
    crate::oscillator::semitone_ratio(semitones)
}

#[cfg(test)]
mod tests {
    use super::{LIVE_KEYS, LiveControl, LiveVoices, POLY_GAIN, VoiceCount, Voicing};
    use crate::generator::{Control, Note, SampleRate, SoundGenerator};

    fn chord(keys: &[Note]) -> LiveControl {
        let mut notes = [None; LIVE_KEYS];
        for (slot, &key) in notes.iter_mut().zip(keys) {
            *slot = Some(key);
        }
        LiveControl {
            voicing: Voicing::Poly(VoiceCount::default(), notes),
            ..LiveControl::default()
        }
    }

    #[test]
    fn triad_renders_three_independent_notes_and_releases_only_one() -> Result<(), &'static str> {
        let rate = SampleRate::new(48_000)?;
        let keys = [Note::new(60)?, Note::new(64)?, Note::new(67)?];
        let mut bank = LiveVoices::new(rate);
        let mut singles = keys.map(|note| {
            let mut voice = SoundGenerator::new(rate);
            voice.apply(&Control {
                note: Some(note),
                ..Control::default()
            });
            voice
        });
        bank.apply(&chord(&keys), &super::HeldNotes::default());
        for frame in 0..30_000 {
            if frame == 4000 {
                bank.apply(&chord(&[keys[0], keys[2]]), &super::HeldNotes::default());
                singles[1].release();
            }
            let expected = singles
                .iter_mut()
                .map(|voice| voice.next_frame()[0])
                .sum::<f64>();
            let [left, right] = bank.next_frame();
            assert!((left - expected * POLY_GAIN).abs() < 1e-12);
            assert_eq!(left.to_bits(), right.to_bits());
        }
        assert_eq!(bank.slots.iter().filter(|slot| !slot.is_idle()).count(), 2);
        Ok(())
    }

    #[test]
    fn unison_stacks_the_priority_note_and_detune_changes_the_stack() -> Result<(), &'static str> {
        let rate = SampleRate::new(48_000)?;
        let keys = [Note::new(60)?, Note::new(67)?];
        let mut held = super::HeldNotes::default();
        for note in keys {
            held.apply(crate::playback::Edge::press(note));
        }
        let mut control = chord(&keys);
        control.keyboard.unison = true;
        control.keyboard.priority = super::NotePriority::Lowest;
        let mut tuned = LiveVoices::new(rate);
        tuned.apply(&control, &held);
        assert_eq!(
            tuned
                .slots
                .iter()
                .filter_map(|slot| slot.note)
                .collect::<Vec<_>>(),
            vec![keys[0]; usize::from(VoiceCount::default().get())],
        );

        control.keyboard.detune = 0;
        let mut centered = LiveVoices::new(rate);
        centered.apply(&control, &held);
        let difference = (0..12_000)
            .map(|_| (centered.next_frame()[0] - tuned.next_frame()[0]).abs())
            .fold(0.0, f64::max);
        assert!(difference > 0.1);

        held.apply(crate::playback::Edge::Off(keys[0]));
        tuned.apply(&control, &held);
        assert!(
            tuned
                .slots
                .iter()
                .filter_map(|slot| slot.note)
                .all(|note| note == keys[1])
        );
        Ok(())
    }

    #[test]
    fn lowering_the_limit_keeps_the_newest_notes_and_caps_release_tails() -> Result<(), &'static str>
    {
        let mut bank = LiveVoices::new(SampleRate::new(48_000)?);
        let keys = [
            Note::new(60)?,
            Note::new(62)?,
            Note::new(64)?,
            Note::new(67)?,
        ];
        bank.apply(&chord(&keys), &super::HeldNotes::default());
        for _ in 0..1000 {
            bank.next_frame();
        }
        let newest_slot = bank
            .slots
            .iter()
            .position(|slot| slot.note == Some(keys[3]))
            .ok_or("Missing voice for the newest key")?;
        let mut reduced = chord(&keys);
        let Voicing::Poly(limit, _) = &mut reduced.voicing else {
            return Err("Expected polyphonic chord");
        };
        *limit = VoiceCount::new(2)?;
        bank.apply(&reduced, &super::HeldNotes::default());
        assert_eq!(bank.slots[newest_slot].note, Some(keys[3]));
        assert!(bank.slots.iter().any(|slot| slot.note == Some(keys[2])));
        assert_eq!(bank.slots.iter().filter(|slot| !slot.is_idle()).count(), 2);

        let Voicing::Poly(_, notes) = &mut reduced.voicing else {
            return Err("Expected polyphonic chord");
        };
        notes.fill(None);
        bank.apply(&reduced, &super::HeldNotes::default());
        assert_eq!(bank.slots.iter().filter(|slot| !slot.is_idle()).count(), 2);
        Ok(())
    }

    #[test]
    fn the_ninth_held_key_reuses_the_oldest_held_notes_voice() -> Result<(), &'static str> {
        let rate = SampleRate::new(48_000)?;
        let mut bank = LiveVoices::new(rate);
        let keys = (60..=68).map(Note::new).collect::<Result<Vec<_>, _>>()?;
        bank.apply(
            &chord(&keys[..usize::from(VoiceCount::default().get())]),
            &super::HeldNotes::default(),
        );
        for _ in 0..480 {
            bank.next_frame();
        }
        bank.apply(&chord(&keys), &super::HeldNotes::default());
        assert!(bank.slots.iter().all(|slot| slot.note != Some(keys[0])));
        assert!(
            keys[1..]
                .iter()
                .all(|&note| bank.slots.iter().any(|slot| slot.note == Some(note)))
        );
        bank.release();
        for _ in 0..24_000 {
            bank.next_frame();
        }
        assert!(bank.slots.iter().all(super::Slot::is_idle));
        Ok(())
    }
}
