//! One render engine for live notes and sample-clocked patches.

mod events;
mod live;
#[cfg(feature = "desktop")]
pub(crate) mod rack;

use events::HeldNotes;
#[cfg(all(feature = "desktop", target_os = "linux"))]
pub(crate) use events::Press;
pub(crate) use events::{Edge, TimedNote};

use live::LiveVoices;
pub(crate) use live::{KeyboardLayout, LIVE_KEYS, LiveControl, VoiceCount, Voicing};
#[cfg(feature = "desktop")]
pub(crate) use live::{KeyboardMode, NotePriority};

pub(crate) const STEREO_INPUTS: usize = 3;
pub(crate) type LayerSet<T> = [Option<T>; STEREO_INPUTS];

pub(crate) fn one_layer<T>(layer: T) -> LayerSet<T> {
    [Some(layer), None, None]
}

use crate::{
    generator::{Control, Note, SampleRate, SoundGenerator},
    performance::WheelOverrides,
    sequencer::{Clock, Position, STEPS},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Step {
    pub(crate) bass: Option<Note>,
    pub(crate) kick: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sequence {
    pub(crate) playing: bool,
    pub(crate) bpm: u16,
    pub(crate) steps: [Step; STEPS],
    pub(crate) bass: Option<Control>,
    pub(crate) kick: Option<Control>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
// The inline commands keep ownership and allocation out of the audio callback.
#[allow(
    clippy::large_enum_variant,
    reason = "The preallocated control queue carries both modes inline."
)]
pub(crate) enum Command {
    Silence,
    Live(LiveControl),
    Sequence(Sequence),
}

#[derive(Clone, Copy)]
enum NoteTarget {
    Keyboard,
    Lane(usize),
}

pub(crate) struct Playback {
    rate: SampleRate,
    live: LiveVoices,
    live_control: LiveControl,
    wheel_overrides: WheelOverrides,
    live_enabled: bool,
    held: HeldNotes,
    snapshot: [Option<Note>; LIVE_KEYS],
    frame: u64,
    routed: [bool; 2],
    lane_notes: [Option<Note>; 2],
    local_notes: [Option<Note>; 2],
    voices: [Box<SoundGenerator>; 2],
    clock: Clock,
    sequence: Option<Sequence>,
    position: Option<Position>,
    latched: Step,
}

impl Playback {
    pub(crate) fn new(rate: SampleRate) -> Self {
        Self {
            rate,
            live: LiveVoices::new(rate),
            live_control: LiveControl::default(),
            wheel_overrides: WheelOverrides::default(),
            live_enabled: false,
            held: HeldNotes::default(),
            snapshot: [None; LIVE_KEYS],
            frame: 0,
            routed: [false; 2],
            lane_notes: [None; 2],
            local_notes: [None; 2],
            voices: std::array::from_fn(|_| Box::new(SoundGenerator::new(rate))),
            clock: Clock::new(rate.hz()),
            sequence: None,
            position: None,
            latched: Step {
                bass: None,
                kick: false,
            },
        }
    }

    pub(crate) fn apply(&mut self, command: &Command) {
        match command {
            Command::Silence => {
                self.sequence = None;
                self.position = None;
                self.clock.reset();
                self.live.reset();
                self.live_enabled = false;
                self.held.clear();
                self.snapshot.fill(None);
                self.lane_notes.fill(None);
                self.local_notes.fill(None);
                for voice in &mut self.voices {
                    voice.reset();
                }
            }
            Command::Live(control) => {
                if self.sequence.take().is_some() {
                    self.stop();
                }
                self.live_enabled = true;
                self.replace_snapshot(control);
            }
            Command::Sequence(sequence) => {
                if self.live_enabled {
                    self.live.release();
                    self.live_enabled = false;
                    self.held.clear();
                    self.snapshot.fill(None);
                }
                let was_playing = self.sequence.is_some_and(|previous| previous.playing);
                if !was_playing || !sequence.playing {
                    self.stop();
                }
                self.sequence = Some(*sequence);
                if let Some(position) = self.position {
                    self.update_lanes(position.gate);
                }
            }
        }
    }

    fn replace_snapshot(&mut self, control: &LiveControl) {
        let snapshot = match control.voicing {
            Voicing::Mono => {
                let mut notes = [None; LIVE_KEYS];
                notes[0] = control.layers.iter().flatten().find_map(|layer| layer.note);
                notes
            }
            Voicing::Poly(_, notes) => notes,
        };
        for &note in self.snapshot.iter().flatten() {
            if !snapshot.contains(&Some(note)) {
                self.held.apply(Edge::Off(note));
            }
        }
        if snapshot != self.snapshot {
            for &note in snapshot.iter().flatten() {
                if self.snapshot.contains(&Some(note)) {
                    self.held.prioritize(note);
                } else {
                    self.held.apply(Edge::press(note));
                }
            }
            self.snapshot = snapshot;
        }
        self.live_control = *control;
        self.apply_held();
    }

    fn apply_held(&mut self) {
        let mut control = self.live_control;
        for layer in control.layers.iter_mut().flatten() {
            layer.wheels = self.wheel_overrides.resolve(layer.wheels);
        }
        match &mut control.voicing {
            Voicing::Mono => {
                for layer in control.layers.iter_mut().flatten() {
                    layer.note = self.held.ordered().last().copied();
                }
            }
            Voicing::Poly(_, notes) => {
                let held = self.held.ordered();
                let recent = &held[held.len().saturating_sub(LIVE_KEYS)..];
                notes.fill(None);
                for (slot, &note) in notes.iter_mut().zip(recent) {
                    *slot = Some(note);
                }
            }
        }
        self.live.apply(&control, &self.held);
    }

    pub(crate) fn note(&mut self, event: TimedNote) -> Result<(), &'static str> {
        if let Edge::On(press) = event.edge {
            let note = press.note;
            if self
                .live_control
                .keyboard
                .active_pads()
                .is_some_and(|pads| !pads.contains(&note.number()))
            {
                return Ok(());
            }
            for (index, control) in self.live_control.layers.iter().enumerate() {
                if let Some(control) = control
                    && self.live_control.keyboard.plays(index, note)
                {
                    let control = Control {
                        wheels: self.wheel_overrides.resolve(control.wheels),
                        ..*control
                    };
                    control.validate_note(note, self.rate)?;
                }
            }
        }
        self.deliver_note(NoteTarget::Keyboard, event);
        Ok(())
    }

    #[cfg(all(feature = "desktop", target_os = "linux"))]
    pub(crate) fn set_wheel_overrides(&mut self, wheels: WheelOverrides) {
        if self.wheel_overrides != wheels {
            self.wheel_overrides = wheels;
            if self.live_enabled {
                self.apply_held();
            }
        }
    }

    fn deliver_note(&mut self, target: NoteTarget, event: TimedNote) {
        debug_assert!(event.frame <= self.frame);
        match target {
            NoteTarget::Keyboard => {
                self.held.apply(event.edge);
                if self.live_enabled {
                    if self.live_control.keyboard.active_pads().is_some()
                        && let Edge::On(press) = event.edge
                    {
                        self.held.update_velocity(press);
                        self.live.retrigger_pad(press.note);
                    }
                    self.apply_held();
                }
            }
            NoteTarget::Lane(lane) => {
                self.local_notes[lane] = match event.edge {
                    Edge::On(press) => Some(press.note),
                    Edge::Off(_) => None,
                };
            }
        }
    }

    #[cfg(all(feature = "desktop", target_os = "linux"))]
    pub(crate) fn uses_drum_pads(&self) -> bool {
        self.live_control.keyboard.active_pads().is_some()
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn accepts_notes(&self) -> bool {
        self.live_enabled
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn has_audio_output(&self) -> bool {
        self.live_enabled
            || self.sequence.is_some_and(|sequence| {
                (sequence.bass.is_some() && !self.routed[0])
                    || (sequence.kick.is_some() && !self.routed[1])
            })
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn route_lane(&mut self, lane: usize, external: bool) {
        if self.routed[lane] != external {
            self.routed[lane] = external;
            self.local_notes[lane] = None;
            self.voices[lane].release();
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn lane_notes(&self) -> [Option<Note>; 2] {
        self.lane_notes
    }

    pub(crate) fn frame(&self) -> u64 {
        self.frame
    }

    fn stop(&mut self) {
        self.position = None;
        self.clock.reset();
        self.lane_notes.fill(None);
        self.local_notes.fill(None);
        for voice in &mut self.voices {
            voice.release();
        }
    }

    fn update_lanes(&mut self, gate: bool) {
        let Some(sequence) = self.sequence else {
            return;
        };
        let notes = [
            self.latched.bass.filter(|_| gate),
            (gate && self.latched.kick).then_some(Note::C2),
        ];
        self.lane_notes = notes;
        for (index, control) in [sequence.bass, sequence.kick].into_iter().enumerate() {
            if let Some(mut control) = control
                && !self.routed[index]
            {
                let desired = if index == 0 {
                    notes[index]
                } else {
                    control.note.filter(|_| notes[index].is_some())
                };
                let current = self.local_notes[index];
                if current != desired {
                    let edge = if let Some(note) = desired {
                        Edge::press(note)
                    } else if let Some(note) = current {
                        Edge::Off(note)
                    } else {
                        unreachable!("A note transition has an onset or a release");
                    };
                    self.deliver_note(NoteTarget::Lane(index), TimedNote::new(self.frame, edge));
                }
                control.note = self.local_notes[index];
                self.voices[index].apply(&control);
            } else {
                self.local_notes[index] = None;
                self.voices[index].release();
            }
        }
    }

    pub(crate) fn advance_sequence(&mut self) {
        if let Some(sequence) = &self.sequence
            && sequence.playing
        {
            let position = self.clock.next(sequence.bpm);
            if self.position != Some(position) {
                if self
                    .position
                    .is_none_or(|previous| previous.step != position.step)
                {
                    self.latched = sequence.steps[usize::from(position.step)];
                }
                self.update_lanes(position.gate);
                self.position = Some(position);
            }
        }
    }

    pub(crate) fn render_frame(&mut self) -> [f64; 2] {
        self.frame += 1;
        let [left_a, right_a] = self.voices[0].next_frame();
        let [left_b, right_b] = self.voices[1].next_frame();
        let [left_live, right_live] = self.live.next_frame();
        [left_a + left_b + left_live, right_a + right_b + right_live]
    }

    pub(crate) fn next_frame(&mut self) -> [f64; 2] {
        self.advance_sequence();
        self.render_frame()
    }

    pub(crate) fn playhead(&self) -> Option<u8> {
        self.position.map(|position| position.step)
    }
}
