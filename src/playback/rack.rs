//! Rack event delivery and audio mixing on the sample clock.

use super::{Command, Edge, Playback, TimedNote};
use crate::{
    generator::{Note, SampleRate},
    sequencer::arrangement::{Plan as TransportPlan, TRACK_LIMIT},
};

#[cfg(target_os = "linux")]
mod midi;

pub(crate) mod effects;
pub(crate) mod mix;
mod transport;
use effects::{EffectLayout, Insert, Target};
use mix::{ChannelMix, Gain, MeterTap, observe};
pub(crate) use transport::Playhead;
use transport::Transport;

#[cfg(test)]
mod mix_tests;

#[cfg(target_os = "linux")]
use crate::performance::{MidiEvent, WheelOverrides};
#[cfg(target_os = "linux")]
use midi::MidiPerformance;

#[derive(Clone, Copy, Default)]
pub(crate) struct Playheads {
    pub(crate) instrument: Option<(usize, u8)>,
    pub(crate) rack: Option<Playhead>,
}

pub(crate) const DRAFT_DEVICE: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoteSource {
    Keys,
    Pointer,
}

pub(crate) struct DeviceFrame {
    pub(crate) id: usize,
    pub(crate) mix: ChannelMix,
    pub(crate) routes: [Option<usize>; 2],
    pub(crate) request: Option<crate::application::PlaybackRequest>,
}

pub(crate) struct InputFrame {
    pub(crate) devices: Vec<DeviceFrame>,
    pub(crate) inserts: Vec<Insert>,
    pub(crate) transport: Result<TransportPlan, &'static str>,
    pub(crate) master_level: f64,
    pub(crate) return_level: f64,
    pub(crate) keyboard: Option<usize>,
    #[cfg(target_os = "linux")]
    pub(crate) midi_target: Option<usize>,
    pub(crate) notes: Vec<(NoteSource, Edge)>,
}

impl Default for InputFrame {
    fn default() -> Self {
        Self {
            devices: Vec::new(),
            inserts: Vec::new(),
            transport: Ok(TransportPlan::default()),
            master_level: 1.0,
            return_level: 1.0,
            keyboard: None,
            #[cfg(target_os = "linux")]
            midi_target: None,
            notes: Vec::new(),
        }
    }
}

pub(crate) struct Slot {
    id: usize,
    playback: Box<Playback>,
    mix: ChannelMix,
    gain: Gain,
    send: Gain,
    meter: MeterTap,
    peaks: [f64; 2],
    routes: [Option<usize>; 2],
    sent: [Option<(usize, Note)>; 2],
}

impl Slot {
    pub(crate) fn new(id: usize, rate: SampleRate) -> Self {
        Self {
            id,
            playback: Box::new(Playback::new(rate)),
            mix: ChannelMix::default(),
            gain: Gain::default(),
            send: Gain::at(0.0),
            meter: MeterTap::default(),
            peaks: [0.0; 2],
            routes: [None; 2],
            sent: [None; 2],
        }
    }

    fn soloed(&self) -> bool {
        self.mix.solo && self.playback.has_audio_output()
    }
}

/// A replacement slot buffer with new DSP instances built outside the callback.
pub(crate) struct RackLayout {
    ids: Vec<usize>,
    slots: Vec<Slot>,
}

impl RackLayout {
    pub(crate) fn new(ids: Vec<usize>, rate: SampleRate, existing: impl Fn(usize) -> bool) -> Self {
        let mut slots = Vec::with_capacity(ids.len());
        slots.extend(
            ids.iter()
                .copied()
                .filter(|&id| !existing(id))
                .map(|id| Slot::new(id, rate)),
        );
        Self { ids, slots }
    }

    pub(crate) fn meters(&self) -> impl Iterator<Item = (usize, MeterTap)> + '_ {
        self.slots.iter().map(|slot| (slot.id, slot.meter.clone()))
    }
}

/// Audio-thread storage grows only by exchanging buffers prepared by the application.
pub(crate) struct RackPlayback {
    slots: Vec<Slot>,
    effects: EffectLayout,
    transport: Transport,
    keyboard: Option<usize>,
    master: Gain,
    aux: Gain,
    aux_peaks: [f64; 2],
    gain_ramp_frames: u32,
    rejected_note: bool,
    held: [[Option<Note>; 128]; 2],
    #[cfg(target_os = "linux")]
    midi: MidiPerformance,
}

impl RackPlayback {
    pub(crate) fn new(rate: SampleRate) -> Self {
        Self {
            slots: Vec::new(),
            effects: EffectLayout::default(),
            transport: Transport::new(rate),
            keyboard: None,
            master: Gain::default(),
            aux: Gain::default(),
            aux_peaks: [0.0; 2],
            gain_ramp_frames: rate.hz().div_ceil(200),
            rejected_note: false,
            held: [[None; 128]; 2],
            #[cfg(target_os = "linux")]
            midi: MidiPerformance::default(),
        }
    }

    fn slot(&self, id: usize) -> Option<usize> {
        self.slots.binary_search_by_key(&id, |slot| slot.id).ok()
    }

    pub(crate) fn replace_slots(&mut self, mut next: RackLayout) -> RackLayout {
        for i in 0..self.slots.len() {
            if next.ids.binary_search(&self.slots[i].id).is_err() {
                for (target, note) in std::mem::take(&mut self.slots[i].sent)
                    .into_iter()
                    .flatten()
                {
                    self.deliver(target, Edge::Off(note));
                }
            }
        }
        for index in (0..self.slots.len()).rev() {
            if next.ids.binary_search(&self.slots[index].id).is_ok() {
                next.slots.push(self.slots.swap_remove(index));
            }
        }
        next.slots.sort_unstable_by_key(|slot| slot.id);
        std::mem::swap(&mut self.slots, &mut next.slots);
        self.update_mix();
        self.transport.invalidate_destinations();
        next
    }

    pub(crate) fn set_transport(&mut self, plan: &TransportPlan) {
        for (target, note) in self.transport.configure(plan).into_iter().flatten() {
            self.deliver(target, Edge::Off(note));
        }
    }

    pub(crate) fn transport_playhead(&self) -> Option<Playhead> {
        self.transport.playhead()
    }

    pub(crate) fn replace_effects(&mut self, layout: EffectLayout) -> EffectLayout {
        self.effects.replace(layout)
    }

    pub(crate) fn set_effect(&mut self, insert: Insert) {
        self.effects.set(insert);
    }

    pub(crate) fn configure(&mut self, id: usize, command: &Command) {
        if let Some(index) = self.slot(id) {
            let player = &mut self.slots[index].playback;
            let before = player.accepts_notes();
            player.apply(command);
            let after = player.accepts_notes();
            if before != after {
                self.transport.invalidate_destinations();
            }
            if before && !after {
                self.transport.forget_destination(id);
                for source in &mut self.slots {
                    for sent in &mut source.sent {
                        if sent.is_some_and(|(target, _)| target == id) {
                            *sent = None;
                        }
                    }
                }
            }
            if self.slots[index].mix.solo {
                self.update_mix();
            }
        }
    }

    pub(crate) fn set_channel_mix(&mut self, id: usize, mix: ChannelMix) {
        if let Some(index) = self.slot(id) {
            let slot = &mut self.slots[index];
            slot.mix = mix;
            slot.send.retarget([mix.send; 2], self.gain_ramp_frames);
            self.update_mix();
        }
    }

    fn update_mix(&mut self) {
        let solo = self.slots.iter().any(Slot::soloed);
        for slot in &mut self.slots {
            let included = !solo || slot.soloed() || slot.id == DRAFT_DEVICE;
            slot.gain
                .retarget(slot.mix.gains(included), self.gain_ramp_frames);
        }
    }

    pub(crate) fn set_return_level(&mut self, level: f64) {
        self.aux.retarget([level; 2], self.gain_ramp_frames);
    }

    pub(crate) fn publish_meters(&mut self) -> [f64; 2] {
        for slot in &mut self.slots {
            slot.meter.publish(std::mem::take(&mut slot.peaks));
        }
        self.effects.publish_meters();
        std::mem::take(&mut self.aux_peaks)
    }

    pub(crate) fn set_master_level(&mut self, level: f64) {
        self.master.retarget([level; 2], self.gain_ramp_frames);
    }

    pub(crate) fn set_routes(&mut self, id: usize, routes: [Option<usize>; 2]) {
        if let Some(index) = self.slot(id) {
            let slot = &mut self.slots[index];
            slot.routes = routes;
            for (lane, target) in routes.into_iter().enumerate() {
                slot.playback.route_lane(lane, target.is_some());
            }
            if slot.mix.solo {
                self.update_mix();
            }
        }
    }

    pub(crate) fn set_keyboard(&mut self, target: Option<usize>) {
        if self.keyboard != target {
            let old = std::mem::replace(&mut self.held, [[None; 128]; 2]);
            if let Some(previous) = self.keyboard {
                for note in old.into_iter().flatten().flatten() {
                    self.deliver(previous, Edge::Off(note));
                }
            }
            self.keyboard = target;
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn set_midi_target(&mut self, target: Option<usize>) {
        if self.midi.target != target {
            self.release_midi_keys();
            self.send_midi_wheels(WheelOverrides::default());
            self.midi.target = target;
            self.send_midi_wheels(self.midi.wheels);
        }
    }

    #[cfg(target_os = "linux")]
    fn release_midi_keys(&mut self) {
        let released = self.midi.release();
        if let Some(target) = self.midi.target {
            for note in released {
                self.deliver(target, Edge::Off(note));
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn send_midi_wheels(&mut self, wheels: WheelOverrides) {
        if let Some(slot) = self.midi.target.and_then(|id| self.slot(id)) {
            self.slots[slot].playback.set_wheel_overrides(wheels);
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn midi(&mut self, event: MidiEvent) {
        match event {
            MidiEvent::Note(edge) => {
                if let Some(target) = self.midi.target {
                    let retrigger = self
                        .slot(target)
                        .is_some_and(|index| self.slots[index].playback.uses_drum_pads());
                    for edge in self.midi.note(edge, retrigger).into_iter().flatten() {
                        self.deliver(target, edge);
                    }
                }
            }
            MidiEvent::Sustain(down) => {
                let released = self.midi.pedal(down);
                if let Some(target) = self.midi.target {
                    for note in released {
                        self.deliver(target, Edge::Off(note));
                    }
                }
            }
            MidiEvent::ReleaseNotes => self.release_midi_keys(),
            MidiEvent::Disconnect => {
                self.release_midi_keys();
                self.midi.unplug();
                self.send_midi_wheels(self.midi.wheels);
            }
            MidiEvent::Bend(value) => {
                self.midi.wheels.bend = Some(value);
                self.send_midi_wheels(self.midi.wheels);
            }
            MidiEvent::Modulation(value) => {
                self.midi.wheels.modulation = Some(value);
                self.send_midi_wheels(self.midi.wheels);
            }
        }
    }

    pub(crate) fn input_note(&mut self, input: NoteSource, edge: Edge) {
        let Some(target) = self.keyboard else {
            return;
        };
        let source = &mut self.held[input as usize];
        let accepted = match edge {
            Edge::On(press) => source[usize::from(press.note.number())]
                .replace(press.note)
                .is_none(),
            Edge::Off(note) => source[usize::from(note.number())].take().is_some(),
        };
        if accepted {
            self.deliver(target, edge);
        }
    }

    fn deliver(&mut self, target: usize, edge: Edge) {
        if let Some(index) = self.slot(target) {
            let playback = &mut self.slots[index].playback;
            if playback.accepts_notes() {
                self.rejected_note |= playback
                    .note(TimedNote::new(playback.frame(), edge))
                    .is_err();
            }
        }
    }

    fn active_target(&self, address: Option<usize>) -> Option<usize> {
        address.filter(|&id| {
            self.slot(id)
                .is_some_and(|index| self.slots[index].playback.accepts_notes())
        })
    }

    fn reconcile_note(
        &mut self,
        previous: Option<transport::Address>,
        next: Option<transport::Address>,
    ) {
        if previous != next {
            if let Some((target, note)) = previous {
                self.deliver(target, Edge::Off(note));
            }
            if let Some((target, note)) = next {
                self.deliver(target, Edge::press(note));
            }
        }
    }

    fn advance_transport(&mut self) {
        if self.transport.advance() {
            for index in 0..TRACK_LIMIT {
                let next = self
                    .transport
                    .request(index)
                    .filter(|(target, _)| self.active_target(Some(*target)).is_some());
                let previous = std::mem::replace(self.transport.sent(index), next);
                self.reconcile_note(previous, next);
            }
        }
    }

    pub(crate) fn next_frame(&mut self) -> [f64; 2] {
        self.advance_transport();
        for slot in &mut self.slots {
            slot.playback.advance_sequence();
        }
        for index in 0..self.slots.len() {
            let notes = self.slots[index].playback.lane_notes();
            for (lane, note) in notes.into_iter().enumerate() {
                let next = note.and_then(|note| {
                    self.active_target(self.slots[index].routes[lane])
                        .map(|target| (target, note))
                });
                let previous = std::mem::replace(&mut self.slots[index].sent[lane], next);
                self.reconcile_note(previous, next);
            }
        }
        let mut sum = [0.0; 2];
        let mut bus = [0.0; 2];
        for slot in &mut self.slots {
            let frame = self
                .effects
                .process(Target::Channel(slot.id), slot.playback.render_frame());
            let post_fader = slot.gain.apply(frame);
            observe(&mut slot.peaks, post_fader);
            add(&mut sum, post_fader);
            add(&mut bus, slot.send.apply(post_fader));
        }
        let returned = self.aux.apply(self.effects.process(Target::Return, bus));
        observe(&mut self.aux_peaks, returned);
        add(&mut sum, returned);
        self.master.apply(self.effects.process(Target::Master, sum))
    }

    pub(crate) fn note_rejected(&self) -> bool {
        self.rejected_note
    }

    pub(crate) fn playhead(&self) -> Option<(usize, u8)> {
        self.slots
            .iter()
            .find_map(|slot| slot.playback.playhead().map(|step| (slot.id, step)))
    }
}

fn add(sum: &mut [f64; 2], frame: [f64; 2]) {
    for (total, sample) in sum.iter_mut().zip(frame) {
        *total += sample;
    }
}
