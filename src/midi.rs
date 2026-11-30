//! ALSA Sequencer adapter. Its worker owns discovery, subscriptions and MIDI decoding.

use std::{
    io::ErrorKind,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread::{self, JoinHandle},
};

use alsa::{
    Direction,
    poll::{self, Descriptors},
    seq::{
        Addr, ClientIter, Connect, EvCtrl, EvNote, Event, EventType, PortCap, PortIter,
        PortSubscribe, PortType, Seq,
    },
};
use anyhow::{Context, Result};

use crate::{
    application::midi::{ControlChange, Port, PortId, Selection, Status, learnable},
    audio::MidiOutput,
    generator::Note,
    performance::{MidiEvent, Velocity},
    playback::{Edge, Press},
};

/// Keep the latest fader position and every switch press between UI frames.
struct ControllerState {
    pending: Vec<ControlChange>,
    high: [bool; 120],
}

#[derive(Clone, Default)]
struct ControllerInbox(Arc<Mutex<ControllerState>>);

impl Default for ControllerState {
    fn default() -> Self {
        Self {
            pending: Vec::new(),
            high: [false; 120],
        }
    }
}

impl ControllerInbox {
    fn receive(&self, mut change: ControlChange) -> bool {
        let Ok(mut state) = self.0.lock() else {
            unreachable!("Only the controller inbox writes the pending changes");
        };
        let high = change.value >= 64;
        let previous = std::mem::replace(&mut state.high[usize::from(change.number)], high);
        change.presses = u32::from(high && !previous);
        let was_empty = state.pending.is_empty();
        if let Some(input) = state
            .pending
            .iter_mut()
            .find(|input| input.number == change.number)
        {
            input.value = change.value;
            input.presses = input.presses.saturating_add(change.presses);
        } else {
            state.pending.push(change);
        }
        was_empty
    }

    fn take(&self) -> Vec<ControlChange> {
        let Ok(mut state) = self.0.lock() else {
            unreachable!("Only the controller inbox writes the pending changes");
        };
        std::mem::take(&mut state.pending)
    }

    fn clear(&self) {
        let Ok(mut state) = self.0.lock() else {
            unreachable!("Only the controller inbox writes the pending changes");
        };
        state.pending.clear();
        state.high.fill(false);
    }
}

pub(crate) struct MidiInput {
    requests: Option<Sender<Selection>>,
    updates: Receiver<Status>,
    worker: Option<JoinHandle<()>>,
    controls: ControllerInbox,
    pub(crate) status: Status,
}

impl MidiInput {
    pub(crate) fn start(mut output: MidiOutput, wake: impl Fn() + Send + 'static) -> Self {
        let (requests, commands) = mpsc::channel();
        let (publisher, updates) = mpsc::channel();
        let mut status = Status::default();
        let controls = ControllerInbox::default();
        let inbox = controls.clone();
        let worker = thread::Builder::new()
            .name("madsynth-midi".into())
            .spawn(move || {
                if let Err(error) = listen(&commands, &publisher, &mut output, &inbox, &wake) {
                    output.fail();
                    inbox.clear();
                    let _ = publisher.send(Status {
                        error: Some(format!("MIDI input stopped: {error:#}")),
                        ..Status::default()
                    });
                    wake();
                }
            });
        let worker = match worker {
            Ok(handle) => Some(handle),
            Err(error) => {
                status.error = Some(format!("Cannot start MIDI input: {error}"));
                None
            }
        };
        Self {
            requests: Some(requests),
            updates,
            worker,
            controls,
            status,
        }
    }

    pub(crate) fn refresh(&mut self) {
        if let Some(status) = self.updates.try_iter().last() {
            self.status = status;
        }
    }

    pub(crate) fn take_controls(&self) -> Vec<ControlChange> {
        self.controls.take()
    }

    pub(crate) fn select(&mut self, selection: Selection) {
        if self
            .requests
            .as_ref()
            .is_some_and(|sender| sender.send(selection).is_err())
        {
            self.refresh();
            self.requests = None;
        }
    }
}

impl Drop for MidiInput {
    fn drop(&mut self) {
        drop(self.requests.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct InputPort {
    seq: Seq,
    address: Addr,
    status: Status,
}

impl InputPort {
    fn open() -> Result<Self> {
        let seq = Seq::open(None, Some(Direction::Capture), true)
            .context("cannot open ALSA Sequencer")?;
        seq.set_client_name(c"MadSynth")?;
        let address = Addr {
            client: seq.client_id()?,
            port: seq.create_simple_port(
                c"Performance Input",
                PortCap::WRITE | PortCap::SUBS_WRITE,
                PortType::MIDI_GENERIC | PortType::APPLICATION,
            )?,
        };
        subscribe(&seq, Addr::system_announce(), address)?;
        let mut port = Self {
            seq,
            address,
            status: Status::default(),
        };
        port.scan();
        Ok(port)
    }

    fn scan(&mut self) {
        self.status.ports = ClientIter::new(&self.seq)
            .filter(|client| client.get_client() != self.address.client)
            .flat_map(|client| PortIter::new(&self.seq, client.get_client()))
            .filter(|port| {
                port.get_type().contains(PortType::MIDI_GENERIC)
                    && port
                        .get_capability()
                        .contains(PortCap::READ | PortCap::SUBS_READ)
            })
            .map(|port| {
                let Addr {
                    client,
                    port: number,
                } = port.addr();
                Port {
                    id: PortId(client, number),
                    name: port
                        .get_name()
                        .map_or_else(|_| format!("ALSA port {client}:{number}"), str::to_owned),
                }
            })
            .collect();
    }

    fn change(&mut self, selection: Selection, output: &mut MidiOutput) -> Result<()> {
        let old = self.status.selection;
        if old == selection {
            return Ok(());
        }
        if let Some(port) = old.port {
            output
                .send(MidiEvent::Disconnect)
                .map_err(anyhow::Error::msg)?;
            if old.port != selection.port && self.seq.get_any_port_info(address(port)).is_ok() {
                self.seq.unsubscribe_port(address(port), self.address)?;
            }
        }
        self.status.selection = Selection {
            port: None,
            channel: selection.channel,
        };
        self.status.error = None;
        if let Some(port) = selection.port {
            let connection = if Some(port) == old.port {
                Ok(())
            } else {
                subscribe(&self.seq, address(port), self.address)
            };
            match connection {
                Ok(()) => self.status.selection.port = Some(port),
                Err(error) => {
                    self.status.error = Some(format!("Cannot connect MIDI port: {error}"));
                }
            }
        }
        Ok(())
    }

    fn receive(
        &mut self,
        output: &mut MidiOutput,
        controls: &ControllerInbox,
        wake: &impl Fn(),
    ) -> Result<()> {
        let mut input = self.seq.input();
        let mut rescan = false;
        // Return to the command receiver even when an external port floods us.
        for _ in 0..128 {
            let event = match input.event_input() {
                Ok(event) => event,
                Err(error) if error_kind(&error) == ErrorKind::WouldBlock => break,
                Err(error) if error_kind(&error) == ErrorKind::Interrupted => continue,
                Err(error) => return Err(error).context("cannot read ALSA MIDI events"),
            };
            let selection = self.status.selection;
            match event.get_type() {
                EventType::PortStart | EventType::PortExit | EventType::PortChange => rescan = true,
                EventType::PortUnsubscribed
                    if event.get_data::<Connect>().is_some_and(|route| {
                        selection.port.map(address) == Some(route.sender)
                            && self.address == route.dest
                    }) =>
                {
                    disconnected(&mut self.status, output)?;
                    controls.clear();
                }
                _ if selection.port.map(address) == Some(event.get_source()) => {
                    match decode(&event, selection.channel) {
                        Some(Decoded::Performance(event)) => {
                            output.send(event).map_err(anyhow::Error::msg)?;
                        }
                        Some(Decoded::Control(change)) if controls.receive(change) => wake(),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        drop(input);
        if rescan {
            self.scan();
            if self
                .status
                .selection
                .port
                .is_some_and(|id| !self.status.ports.iter().any(|port| port.id == id))
            {
                disconnected(&mut self.status, output)?;
                controls.clear();
            }
        }
        Ok(())
    }
}

fn listen(
    commands: &Receiver<Selection>,
    states: &Sender<Status>,
    output: &mut MidiOutput,
    controls: &ControllerInbox,
    wake: &impl Fn(),
) -> Result<()> {
    let mut port = InputPort::open()?;
    let mut descriptors = (&port.seq, Some(Direction::Capture)).get()?;
    let mut last = Status::default();
    loop {
        match commands.try_recv() {
            Ok(selection) => {
                controls.clear();
                port.change(selection, output)?;
            }
            Err(TryRecvError::Disconnected) => return Ok(()),
            Err(TryRecvError::Empty) => {}
        }
        if port.status != last {
            last = port.status.clone();
            if states.send(last.clone()).is_err() {
                return Ok(());
            }
            wake();
        }
        match poll::poll(&mut descriptors, 16) {
            Ok(_) => port.receive(output, controls, wake)?,
            Err(error) if error_kind(&error) == ErrorKind::Interrupted => {}
            Err(error) => return Err(error).context("cannot wait for ALSA MIDI events"),
        }
    }
}

fn disconnected(status: &mut Status, output: &mut MidiOutput) -> Result<()> {
    status.selection.port = None;
    status.error = Some("MIDI port disconnected. Select it again to reconnect.".into());
    output
        .send(MidiEvent::Disconnect)
        .map_err(anyhow::Error::msg)
}

fn address(PortId(client, port): PortId) -> Addr {
    Addr { client, port }
}

fn subscribe(seq: &Seq, sender: Addr, dest: Addr) -> alsa::Result<()> {
    let subscription = PortSubscribe::empty()?;
    subscription.set_sender(sender);
    subscription.set_dest(dest);
    seq.subscribe_port(&subscription)
}

fn error_kind(error: &alsa::Error) -> ErrorKind {
    std::io::Error::from_raw_os_error(error.errno()).kind()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Decoded {
    Performance(MidiEvent),
    Control(ControlChange),
}

impl From<MidiEvent> for Decoded {
    fn from(event: MidiEvent) -> Self {
        Self::Performance(event)
    }
}

fn decode(event: &Event<'_>, channel: u8) -> Option<Decoded> {
    match event.get_type() {
        EventType::Noteon | EventType::Noteoff => {
            let data = event.get_data::<EvNote>()?;
            if data.channel != channel || data.velocity > 127 {
                return None;
            }
            let note = Note::new(data.note).ok()?;
            let edge = if event.get_type() == EventType::Noteon && data.velocity > 0 {
                Edge::On(Press {
                    note,
                    velocity: Velocity::from_midi(data.velocity)?,
                })
            } else {
                Edge::Off(note)
            };
            Some(MidiEvent::Note(edge).into())
        }
        EventType::Pitchbend | EventType::Controller => {
            let data = event.get_data::<EvCtrl>()?;
            if data.channel != channel {
                return None;
            }
            match (event.get_type(), data.param, data.value) {
                (EventType::Pitchbend, _, value @ -8192..=8191) => {
                    let value = i16::try_from(value).ok()?;
                    let limit = if value < 0 { 8192.0 } else { 8191.0 };
                    Some(MidiEvent::Bend(f32::from(value) / limit).into())
                }
                (EventType::Controller, 1, value @ 0..=127) => {
                    Some(MidiEvent::Modulation(f32::from(u8::try_from(value).ok()?) / 127.0).into())
                }
                (EventType::Controller, 64, value @ 0..=127) => {
                    Some(MidiEvent::Sustain(value >= 64).into())
                }
                (EventType::Controller, 123, 0..=127) => Some(MidiEvent::ReleaseNotes.into()),
                (EventType::Controller, number @ 0..=119, value @ 0..=127) => {
                    let number = u8::try_from(number).ok()?;
                    let value = u8::try_from(value).ok()?;
                    learnable(number).then_some(Decoded::Control(ControlChange {
                        number,
                        value,
                        presses: 0,
                    }))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
