//! Standalone CPAL adapter. The audio callback exclusively owns playback.

use anyhow::{Context, Result, bail};
use cpal::{
    ErrorKind, FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering},
    },
};

use crate::{
    generator::SampleRate,
    playback::{
        Command, Edge,
        rack::{
            NoteSource, Playhead, Playheads, RackLayout, RackPlayback,
            effects::{EffectLayout, Insert},
            mix::ChannelMix,
        },
    },
    sequencer::arrangement::Plan as TransportPlan,
};

#[cfg(target_os = "linux")]
use crate::performance::MidiEvent;

const CONTROL_CAPACITY: usize = 256;

#[allow(
    clippy::large_enum_variant,
    reason = "Control updates use the existing bounded prepared-voice representation."
)]
pub(crate) enum RackMessage {
    Slots(RackLayout),
    Effects(EffectLayout),
    EffectControls(Insert),
    Transport(TransportPlan),
    Configure(usize, Command),
    ChannelMix(usize, ChannelMix),
    MasterLevel(f64),
    ReturnLevel(f64),
    Routes(usize, [Option<usize>; 2]),
    Keyboard(Option<usize>),
    #[cfg(target_os = "linux")]
    MidiTarget(Option<usize>),
    Note {
        frame: u64,
        input: NoteSource,
        edge: Edge,
    },
}

enum Retired {
    Slots(RackLayout),
    Effects(EffectLayout),
}

pub(crate) struct AudioControls {
    input: rtrb::Producer<RackMessage>,
    retired: rtrb::Consumer<Retired>,
    state: Arc<StreamState>,
    #[cfg(target_os = "linux")]
    pub(crate) midi: Option<MidiOutput>,
}

impl AudioControls {
    pub(crate) fn send(&mut self, command: RackMessage) -> Result<(), &'static str> {
        self.reclaim();
        self.input.push(command).map_err(
            |_| "Audio control queue is full. Playback must stop; restart MadSynth to resume.",
        )
    }

    pub(crate) fn reclaim(&mut self) {
        while let Ok(retired) = self.retired.pop() {
            match retired {
                Retired::Slots(slots) => drop(slots),
                Retired::Effects(effects) => drop(effects),
            }
        }
    }

    pub(crate) fn input_frame(&self) -> u64 {
        self.state.next_block.load(Ordering::Acquire)
    }
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
struct TimedMidi {
    frame: u64,
    event: MidiEvent,
}

/// Lock-free ingress for the native MIDI worker. Input is stamped at receipt
/// with the earliest unrendered block boundary.
#[cfg(target_os = "linux")]
pub(crate) struct MidiOutput {
    events: rtrb::Producer<TimedMidi>,
    state: Arc<StreamState>,
}

#[cfg(target_os = "linux")]
impl MidiOutput {
    pub(crate) fn send(&mut self, event: MidiEvent) -> Result<(), &'static str> {
        let frame = self.state.next_block.load(Ordering::Acquire);
        self.events.push(TimedMidi { frame, event }).map_err(|_| {
            self.fail();
            "MIDI input overflow. Restart MadSynth to reconnect MIDI."
        })
    }

    pub(crate) fn fail(&self) {
        self.state.midi_fault.store(1, Ordering::Release);
    }
}

#[cfg(target_os = "linux")]
struct MidiReader {
    events: rtrb::Consumer<TimedMidi>,
    pending: Option<TimedMidi>,
    state: Arc<StreamState>,
    disabled: bool,
}

#[cfg(target_os = "linux")]
impl MidiReader {
    fn apply(
        &mut self,
        rack: &mut RackPlayback,
        frame: u64,
        next_note: &mut u64,
        budget: &mut usize,
    ) {
        if self.disabled {
            return;
        }
        if self.state.midi_fault.load(Ordering::Acquire) != 0 {
            rack.midi(MidiEvent::Disconnect);
            self.disabled = true;
            return;
        }
        while *budget != 0 {
            let Some(message) = self.pending.take().or_else(|| self.events.pop().ok()) else {
                break;
            };
            let note = matches!(message.event, MidiEvent::Note(_));
            let due = if note {
                message.frame.max(*next_note)
            } else {
                message.frame
            };
            if due > frame {
                self.pending = Some(message);
                break;
            }
            rack.midi(message.event);
            if note {
                *next_note = frame + 1;
            }
            *budget -= 1;
        }
    }
}

struct ControlReader {
    input: rtrb::Consumer<RackMessage>,
    retired: rtrb::Producer<Retired>,
    pending: Option<RackMessage>,
    next_note: u64,
    #[cfg(target_os = "linux")]
    midi: MidiReader,
}

impl ControlReader {
    fn retire(&mut self, retired: Retired) {
        // This is the sole producer and capacity was checked above.
        if self.retired.push(retired).is_err() {
            unreachable!("The rack retirement queue has capacity");
        }
    }

    fn apply_pending(&mut self, rack: &mut RackPlayback, frame: u64, budget: &mut usize) {
        while *budget != 0 {
            let Some(message) = self.pending.take().or_else(|| self.input.pop().ok()) else {
                break;
            };
            match message {
                RackMessage::Note { frame: target, .. } if target.max(self.next_note) > frame => {
                    self.pending = Some(message);
                    break;
                }
                RackMessage::Slots(_) | RackMessage::Effects(_) if self.retired.is_full() => {
                    self.pending = Some(message);
                    break;
                }
                RackMessage::Slots(slots) => self.retire(Retired::Slots(rack.replace_slots(slots))),
                RackMessage::Effects(effects) => {
                    self.retire(Retired::Effects(rack.replace_effects(effects)));
                }
                RackMessage::EffectControls(insert) => rack.set_effect(insert),
                RackMessage::Transport(plan) => rack.set_transport(&plan),
                RackMessage::Configure(id, control) => rack.configure(id, &control),
                RackMessage::ChannelMix(id, mix) => rack.set_channel_mix(id, mix),
                RackMessage::MasterLevel(level) => rack.set_master_level(level),
                RackMessage::ReturnLevel(level) => rack.set_return_level(level),
                RackMessage::Routes(id, routes) => rack.set_routes(id, routes),
                RackMessage::Keyboard(target) => rack.set_keyboard(target),
                #[cfg(target_os = "linux")]
                RackMessage::MidiTarget(target) => rack.set_midi_target(target),
                RackMessage::Note { input, edge, .. } => {
                    rack.input_note(input, edge);
                    // When a batch arrives late, each ordered edge still reaches a rendered frame.
                    self.next_note = frame + 1;
                }
            }
            *budget -= 1;
        }
        #[cfg(target_os = "linux")]
        self.midi.apply(rack, frame, &mut self.next_note, budget);
    }
}

fn control_queue(state: Arc<StreamState>) -> (AudioControls, ControlReader) {
    let (producer, consumer) = rtrb::RingBuffer::new(CONTROL_CAPACITY);
    let (retire, retired) = rtrb::RingBuffer::new(CONTROL_CAPACITY);
    #[cfg(target_os = "linux")]
    let (midi_in, midi_out) = rtrb::RingBuffer::new(CONTROL_CAPACITY);
    (
        AudioControls {
            input: producer,
            retired,
            #[cfg(target_os = "linux")]
            midi: Some(MidiOutput {
                events: midi_in,
                state: Arc::clone(&state),
            }),
            state: Arc::clone(&state),
        },
        ControlReader {
            input: consumer,
            retired: retire,
            pending: None,
            next_note: 0,
            #[cfg(target_os = "linux")]
            midi: MidiReader {
                events: midi_out,
                pending: None,
                state,
                disabled: false,
            },
        },
    )
}

const STOPPED: u8 = u8::MAX;

struct StreamState {
    fault: AtomicU8,
    dropouts: AtomicUsize,
    step: AtomicU8,
    sequencer: AtomicUsize,
    rack_position: AtomicU64,
    next_block: AtomicU64,
    master_peaks: [AtomicU64; 2],
    return_peaks: [AtomicU64; 2],
    #[cfg(target_os = "linux")]
    midi_fault: AtomicU8,
}

impl Default for StreamState {
    fn default() -> Self {
        Self {
            fault: AtomicU8::new(0),
            dropouts: AtomicUsize::new(0),
            step: AtomicU8::new(STOPPED),
            sequencer: AtomicUsize::new(0),
            rack_position: AtomicU64::new(0),
            next_block: AtomicU64::new(0),
            master_peaks: std::array::from_fn(|_| AtomicU64::new(0)),
            return_peaks: std::array::from_fn(|_| AtomicU64::new(0)),
            #[cfg(target_os = "linux")]
            midi_fault: AtomicU8::new(0),
        }
    }
}

/// Owns the native stream and its terminal-error receiver.
pub(crate) struct AudioOutput {
    stream: Option<cpal::Stream>,
    errors: rtrb::Consumer<cpal::Error>,
    state: Arc<StreamState>,
    description: String,
    pub(crate) sample_rate: SampleRate,
}

impl AudioOutput {
    pub(crate) fn open() -> Result<(Self, AudioControls)> {
        let device = cpal::default_host()
            .default_output_device()
            .context("No default audio output device is available")?;
        let supported = device
            .default_output_config()
            .context("Cannot query the output device configuration")?;
        let format = supported.sample_format();
        let config = supported.config();
        if config.channels == 0 {
            bail!("Audio output reports zero channels");
        }
        let sample_rate = SampleRate::new(config.sample_rate).map_err(anyhow::Error::msg)?;
        let rack = RackPlayback::new(sample_rate);
        let description = format!(
            "Default output · {} Hz · {} channels",
            config.sample_rate, config.channels
        );
        let (errors_in, errors) = rtrb::RingBuffer::new(1);
        let state = Arc::new(StreamState::default());
        let (input, output) = control_queue(Arc::clone(&state));
        let on_error = stream_error_callback(Arc::clone(&state), errors_in);
        let stream = match format {
            SampleFormat::F32 => {
                build::<f32>(&device, config, rack, output, Arc::clone(&state), on_error)
            }
            SampleFormat::F64 => {
                build::<f64>(&device, config, rack, output, Arc::clone(&state), on_error)
            }
            SampleFormat::I16 => {
                build::<i16>(&device, config, rack, output, Arc::clone(&state), on_error)
            }
            SampleFormat::U16 => {
                build::<u16>(&device, config, rack, output, Arc::clone(&state), on_error)
            }
            other => bail!("Unsupported audio sample format: {other:?}"),
        }
        .context("Cannot create the audio output stream")?;
        stream
            .play()
            .context("Cannot start the audio output stream")?;
        Ok((
            Self {
                stream: Some(stream),
                errors,
                state,
                description,
                sample_rate,
            },
            input,
        ))
    }

    /// Destroy native stream resources on the application thread after a fatal error.
    pub(crate) fn stop(&mut self) {
        drop(self.stream.take());
        self.state.step.store(STOPPED, Ordering::Relaxed);
        self.state.rack_position.store(0, Ordering::Relaxed);
    }

    pub(crate) fn status(&self) -> Cow<'_, str> {
        let dropouts = self.state.dropouts.load(Ordering::Relaxed);
        if dropouts == 0 {
            Cow::Borrowed(&self.description)
        } else {
            Cow::Owned(format!(
                "{} · Audio buffer dropouts: {dropouts}",
                self.description
            ))
        }
    }

    pub(crate) fn playheads(&self) -> Playheads {
        let step = self.state.step.load(Ordering::Acquire);
        let instrument =
            (step != STOPPED).then(|| (self.state.sequencer.load(Ordering::Relaxed), step));
        let bytes = self
            .state
            .rack_position
            .load(Ordering::Relaxed)
            .to_le_bytes();
        let rack = (bytes[0] != 0).then(|| Playhead {
            step: bytes[0] - 1,
            bar: u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]),
        });
        Playheads { instrument, rack }
    }

    pub(crate) fn take_master_peaks(&self) -> [f64; 2] {
        self.state
            .master_peaks
            .each_ref()
            .map(|peak| f64::from_bits(peak.swap(0, Ordering::Relaxed)))
    }

    pub(crate) fn take_return_peaks(&self) -> [f64; 2] {
        self.state
            .return_peaks
            .each_ref()
            .map(|peak| f64::from_bits(peak.swap(0, Ordering::Relaxed)))
    }

    pub(crate) fn poll_error(&mut self) -> Option<String> {
        let fault = self.state.fault.load(Ordering::Acquire);
        if fault == 0 {
            return None;
        }
        if fault == 3 {
            return Some("A routed note exceeded the audio output's Nyquist limit. Restart MadSynth to resume.".into());
        }
        if fault == 2 {
            return Some("Audio error-reporting contract failed: terminal error queue was full. Restart MadSynth.".into());
        }
        match self.errors.pop() {
            Ok(error) => Some(format!(
                "Audio output failed: {error}. Restart MadSynth to reconnect."
            )),
            Err(rtrb::PopError::Empty) => {
                Some("Audio error-reporting contract failed: terminal stream failure has no queued error. Restart MadSynth.".into())
            }
        }
    }
}

fn stream_error_callback(
    state: Arc<StreamState>,
    mut errors: rtrb::Producer<cpal::Error>,
) -> impl FnMut(cpal::Error) + Send + 'static {
    let mut reported = false;
    move |error| {
        // CPAL recovers the output stream after a buffer underrun.
        if error.kind() == ErrorKind::Xrun {
            state.dropouts.fetch_add(1, Ordering::Relaxed);
        } else if !reported {
            let code = if errors.push(error).is_ok() { 1 } else { 2 };
            state.fault.store(code, Ordering::Release);
            reported = true;
        }
    }
}

fn build<T: SizedSample + FromSample<f64>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut rack: RackPlayback,
    mut controls: ControlReader,
    state: Arc<StreamState>,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let mut frame = 0_u64;
    device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            if state.fault.load(Ordering::Acquire) != 0 {
                data.fill(T::from_sample(0.0));
                return;
            }
            let end = frame + (data.len() / channels) as u64;
            state.next_block.store(end, Ordering::Release);
            let mut budget = CONTROL_CAPACITY;
            let mut peaks = [0.0_f64; 2];
            render(data, channels, || {
                controls.apply_pending(&mut rack, frame, &mut budget);
                frame += 1;
                let output = rack.next_frame();
                for (peak, sample) in peaks.iter_mut().zip(output) {
                    *peak = peak.max(sample.abs());
                }
                output
            });
            if rack.note_rejected() {
                let _ = state
                    .fault
                    .compare_exchange(0, 3, Ordering::AcqRel, Ordering::Acquire);
                data.fill(T::from_sample(0.0));
            } else {
                // Positive f64 bit patterns preserve ordering. Publish once per callback.
                for (published, peak) in state.master_peaks.iter().zip(peaks) {
                    published.fetch_max(peak.to_bits(), Ordering::Relaxed);
                }
            }
            for (published, peak) in state.return_peaks.iter().zip(rack.publish_channel_peaks()) {
                published.fetch_max(peak.to_bits(), Ordering::Relaxed);
            }
            let step = rack.playhead().map_or(STOPPED, |(id, step)| {
                state.sequencer.store(id, Ordering::Relaxed);
                step
            });
            state.step.store(step, Ordering::Release);
            let position = rack.transport_playhead().map_or(0, |position| {
                (u64::from(position.bar) << 8) | (u64::from(position.step) + 1)
            });
            state.rack_position.store(position, Ordering::Relaxed);
        },
        on_error,
        Some(std::time::Duration::from_secs(2)),
    )
}

/// Render once per frame and fold left/right together for mono devices.
fn render<T: SizedSample + FromSample<f64>>(
    data: &mut [T],
    channels: usize,
    mut next_frame: impl FnMut() -> [f64; 2],
) {
    for frame in data.chunks_exact_mut(channels) {
        let [left, right] = next_frame();
        frame.fill(T::from_sample(f64::midpoint(left, right)));
        if let [channel_left, channel_right, ..] = frame {
            *channel_left = T::from_sample(left);
            *channel_right = T::from_sample(right);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod midi_tests;

#[cfg(test)]
mod tests {
    use super::{
        AudioControls, CONTROL_CAPACITY, ControlReader, RackMessage, StreamState, control_queue,
        render, stream_error_callback,
    };
    use crate::{
        application::{ControlSink, Controller, VoiceRequest},
        generator::SampleRate,
        playback::{
            Command,
            rack::{RackLayout, RackPlayback},
        },
    };
    use std::sync::Arc;

    struct VoiceSink(AudioControls);
    impl ControlSink for VoiceSink {
        fn publish(&mut self, command: &Command) -> Result<(), &'static str> {
            self.0.send(RackMessage::Configure(0, *command))
        }
    }

    fn controls() -> (VoiceSink, ControlReader) {
        let (input, output) = control_queue(Arc::new(StreamState::default()));
        (VoiceSink(input), output)
    }

    fn test_rack() -> Result<RackPlayback, &'static str> {
        let rate = SampleRate::new(48_000)?;
        let mut rack = RackPlayback::new(rate);
        rack.replace_slots(RackLayout::new(vec![0], rate, |_| false));
        Ok(rack)
    }

    #[test]
    fn buffer_dropouts_leave_audio_running_and_preserve_the_first_fatal_error() {
        use cpal::ErrorKind;
        use std::sync::atomic::Ordering;

        let state = Arc::new(StreamState::default());
        let (sender, mut errors) = rtrb::RingBuffer::new(1);
        let mut report = stream_error_callback(Arc::clone(&state), sender);

        report(ErrorKind::Xrun.into());
        report(ErrorKind::Xrun.into());
        assert_eq!(state.dropouts.load(Ordering::Relaxed), 2);
        assert_eq!(state.fault.load(Ordering::Acquire), 0);
        assert!(errors.is_empty());

        report(ErrorKind::DeviceNotAvailable.into());
        report(ErrorKind::BackendError.into());
        assert_eq!(state.fault.load(Ordering::Acquire), 1);
        assert_eq!(
            errors.pop().map(|error| error.kind()),
            Ok(ErrorKind::DeviceNotAvailable)
        );
        assert!(errors.is_empty());
    }

    #[test]
    fn control_queue_overflow_is_explicit_and_does_not_commit_application_state()
    -> Result<(), &'static str> {
        let (input, mut output) = controls();
        let mut controller = Controller::new(input, SampleRate::new(48_000)?)?;
        for index in 1..CONTROL_CAPACITY {
            controller.update(
                &crate::playback::one_layer(VoiceRequest {
                    note: Some(if index % 2 == 0 { 60 } else { 69 }),
                    ..VoiceRequest::default()
                }),
                crate::playback::Voicing::Mono,
                crate::playback::KeyboardLayout::default(),
            )?;
        }
        assert!(controller.release().is_err());
        // A failed release did not overwrite or silently discard accepted commands.
        assert!(matches!(
            output.input.pop(),
            Ok(RackMessage::Configure(0, Command::Live(control)))
                if control == crate::playback::LiveControl::default()
        ));
        controller.release()?;
        let mut last = None;
        while let Ok(RackMessage::Configure(0, control)) = output.input.pop() {
            last = Some(control);
        }
        assert_eq!(
            last.map(|command| match command {
                Command::Live(control) => control.layers[0].and_then(|layer| layer.note),
                Command::Silence | Command::Sequence(_) => unreachable!("Expected a live command"),
            }),
            Some(None)
        );
        Ok(())
    }

    #[test]
    fn release_then_same_note_retrigger_is_not_coalesced() -> Result<(), &'static str> {
        let (input, mut output) = controls();
        let mut controller = Controller::new(input, SampleRate::new(48_000)?)?;
        let request = VoiceRequest {
            note: Some(69),
            attack_ms: 10.0,
            decay_ms: 10.0,
            sustain: 0.2,
            release_ms: 100.0,
            ..VoiceRequest::default()
        };
        let mut voice = test_rack()?;
        controller.update(
            &crate::playback::one_layer(request),
            crate::playback::Voicing::Mono,
            crate::playback::KeyboardLayout::default(),
        )?;
        output.apply_pending(&mut voice, 0, &mut { CONTROL_CAPACITY });
        let mut buffer = vec![0.0_f64; 4800];
        render(&mut buffer, 1, || voice.next_frame());
        let sustained_peak = buffer[2400..]
            .iter()
            .fold(0.0_f64, |peak, value| peak.max(value.abs()));
        controller.release()?;
        controller.update(
            &crate::playback::one_layer(request),
            crate::playback::Voicing::Mono,
            crate::playback::KeyboardLayout::default(),
        )?;
        output.apply_pending(&mut voice, 0, &mut { CONTROL_CAPACITY });
        render(&mut buffer, 1, || voice.next_frame());
        let retriggered_peak = buffer
            .iter()
            .fold(0.0_f64, |peak, value| peak.max(value.abs()));
        assert!(retriggered_peak > sustained_peak * 3.0);
        Ok(())
    }

    #[test]
    fn silencing_an_instrument_clears_held_notes_and_release_tails() -> Result<(), &'static str> {
        let rate = SampleRate::new(48_000)?;
        let (input, mut output) = controls();
        let mut controller = Controller::new(input, rate)?;
        let mut playback = test_rack()?;
        let request = VoiceRequest {
            note: Some(69),
            release_ms: 500.0,
            ..VoiceRequest::default()
        };
        controller.update(
            &crate::playback::one_layer(request),
            crate::playback::Voicing::Mono,
            crate::playback::KeyboardLayout::default(),
        )?;
        output.apply_pending(&mut playback, 0, &mut { CONTROL_CAPACITY });
        let mut buffer = [0.0_f64; 512];
        render(&mut buffer, 2, || playback.next_frame());
        assert!(buffer.iter().any(|sample| sample.abs() > 0.001));

        controller.silence()?;
        output.apply_pending(&mut playback, 0, &mut { CONTROL_CAPACITY });
        render(&mut buffer, 2, || playback.next_frame());
        assert!(buffer.iter().all(|&sample| sample == 0.0));
        Ok(())
    }

    #[test]
    fn integer_output_uses_each_formats_silence_equilibrium() -> Result<(), &'static str> {
        let mut voice = test_rack()?;
        let mut signed = [-1_i16; 32];
        let mut unsigned = [0_u16; 32];
        render(&mut signed, 2, || voice.next_frame());
        render(&mut unsigned, 2, || voice.next_frame());
        assert!(signed.iter().all(|&sample| sample == 0));
        assert!(unsigned.iter().all(|&sample| sample == 32_768));
        Ok(())
    }

    #[test]
    fn ordered_application_commands_render_stereo_and_release() -> Result<(), &'static str> {
        let (input, mut output) = controls();
        let mut controller = Controller::new(input, SampleRate::new(48_000)?)?;
        let mut voice = test_rack()?;
        controller.update(
            &crate::playback::one_layer(VoiceRequest {
                note: Some(69),
                ..VoiceRequest::default()
            }),
            crate::playback::Voicing::Mono,
            crate::playback::KeyboardLayout::default(),
        )?;
        output.apply_pending(&mut voice, 0, &mut { CONTROL_CAPACITY });
        let mut samples = [0.0_f32; 2_000];
        render(&mut samples, 2, || voice.next_frame());
        assert!(samples.iter().any(|sample| sample.abs() > 0.1));
        assert!(
            samples
                .as_chunks::<2>()
                .0
                .iter()
                .all(|frame| (frame[0] - frame[1]).abs() < f32::EPSILON)
        );
        controller.update(
            &crate::playback::one_layer(VoiceRequest {
                note: Some(72),
                graph: crate::voice_graph::Plan::oscillator(
                    crate::application::OscillatorRequest {
                        level_db: -6.0,
                        ..crate::application::OscillatorRequest::default()
                    },
                ),
                ..VoiceRequest::default()
            }),
            crate::playback::Voicing::Mono,
            crate::playback::KeyboardLayout::default(),
        )?;
        controller.release()?;
        output.apply_pending(&mut voice, 0, &mut { CONTROL_CAPACITY });
        for _ in 0..24 {
            render(&mut samples, 2, || voice.next_frame());
        }
        assert!(
            samples[1_000..]
                .iter()
                .all(|sample| sample.abs() < f32::EPSILON)
        );
        Ok(())
    }
    #[test]
    fn routed_sequence_and_keyboard_mix_and_survive_keyboard_retargeting()
    -> Result<(), &'static str> {
        use crate::{
            generator::{Control, Note, VoiceOutput},
            playback::{Edge, LiveControl, Sequence, Step, rack::NoteSource},
        };
        let rate = SampleRate::new(48_000)?;
        let (mut sink, mut reader) = controls();
        let mut rack = RackPlayback::new(rate);
        sink.0.send(RackMessage::Slots(RackLayout::new(
            vec![0, 1, 2],
            rate,
            |_| false,
        )))?;
        let control = |pan| -> Result<_, &'static str> {
            Ok(Command::Live(LiveControl {
                layers: crate::playback::one_layer(Control {
                    output: VoiceOutput::new(-3.0, pan)?,
                    ..Control::default()
                }),
                ..LiveControl::default()
            }))
        };
        let bass = Note::new(36)?;
        let keyboard = Note::new(69)?;
        sink.0.send(RackMessage::Configure(1, control(-1.0)?))?;
        sink.0.send(RackMessage::Configure(2, control(1.0)?))?;
        sink.0.send(RackMessage::Routes(0, [Some(1), None]))?;
        sink.0.send(RackMessage::Configure(
            0,
            Command::Sequence(Sequence {
                playing: true,
                bpm: 120,
                steps: [Step {
                    bass: Some(bass),
                    kick: false,
                }; crate::sequencer::STEPS],
                bass: None,
                kick: None,
            }),
        ))?;
        sink.0.send(RackMessage::Keyboard(Some(2)))?;
        sink.0.send(RackMessage::Note {
            frame: 400,
            input: NoteSource::Keys,
            edge: Edge::press(keyboard),
        })?;
        let mut budget = CONTROL_CAPACITY;
        let mut right = 0.0_f64;
        let mut left = 0.0_f64;
        for frame in 0..1000 {
            reader.apply_pending(&mut rack, frame, &mut budget);
            let [a, b] = rack.next_frame();
            if frame < 400 {
                assert!(b.abs() < f64::EPSILON);
            }
            left = left.max(a.abs());
            right = right.max(b.abs());
        }
        assert!(left > 0.05 && right > 0.05);
        assert_eq!(rack.playhead(), Some((0, 0)));
        sink.0.send(RackMessage::Keyboard(Some(1)))?;
        reader.apply_pending(&mut rack, 1000, &mut budget);
        sink.0.send(RackMessage::Configure(2, Command::Silence))?;
        reader.apply_pending(&mut rack, 1001, &mut budget);
        let mut remaining_bass = 0.0_f64;
        for _ in 0..1000 {
            let [a, b] = rack.next_frame();
            assert!(b.abs() < f64::EPSILON);
            remaining_bass = remaining_bass.max(a.abs());
        }
        assert!(remaining_bass > 0.05);
        assert_eq!(rack.playhead(), Some((0, 0)));
        Ok(())
    }

    #[test]
    fn a_late_press_and_release_still_get_distinct_render_frames() -> Result<(), &'static str> {
        use crate::{
            generator::Note,
            playback::{Edge, LiveControl, rack::NoteSource},
        };
        let (mut sink, mut reader) = controls();
        let mut rack = test_rack()?;
        sink.0.send(RackMessage::Configure(
            0,
            Command::Live(LiveControl::default()),
        ))?;
        sink.0.send(RackMessage::Keyboard(Some(0)))?;
        let note = Note::new(69)?;
        for edge in [Edge::press(note), Edge::Off(note)] {
            sink.0.send(RackMessage::Note {
                frame: 1,
                input: NoteSource::Keys,
                edge,
            })?;
        }
        let mut budget = CONTROL_CAPACITY;
        reader.apply_pending(&mut rack, 64, &mut budget);
        assert!(matches!(
            reader.pending,
            Some(RackMessage::Note {
                edge: Edge::Off(_),
                ..
            })
        ));
        rack.next_frame();
        reader.apply_pending(&mut rack, 65, &mut budget);
        assert!(reader.pending.is_none());
        Ok(())
    }
}
