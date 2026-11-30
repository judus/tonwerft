use super::{AudioControls, CONTROL_CAPACITY, RackMessage, StreamState, control_queue};
use crate::{
    application::{ControlSink, Controller},
    envelope::EnvelopeSettings,
    generator::{Control, Note, SampleRate},
    instrument::{Prepared, document::InstrumentFile},
    performance::{MidiEvent, Wheels},
    playback::{
        Command, Edge, LiveControl, one_layer,
        rack::{NoteSource, RackLayout, RackPlayback},
    },
};
use std::sync::{Arc, atomic::Ordering};

fn stream_state() -> Arc<StreamState> {
    Arc::new(StreamState::default())
}

#[test]
fn midi_notes_enter_at_the_audio_boundary_and_disconnect_preserves_virtual_notes()
-> Result<(), &'static str> {
    let state = stream_state();
    let (mut sink, mut output) = control_queue(Arc::clone(&state));
    let mut midi = sink.midi.take().ok_or("Missing MIDI ingress")?;
    let rate = SampleRate::new(48_000)?;
    let mut rack = RackPlayback::new(rate);
    sink.send(RackMessage::Slots(RackLayout::new(vec![0], rate, |_| {
        false
    })))?;
    sink.send(RackMessage::Configure(
        0,
        Command::Live(LiveControl {
            layers: one_layer(Control {
                envelope: EnvelopeSettings::new(1.0, 1.0, 1.0, 1.0)?,
                ..Control::default()
            }),
            ..LiveControl::default()
        }),
    ))?;
    sink.send(RackMessage::Keyboard(Some(0)))?;
    sink.send(RackMessage::MidiTarget(Some(0)))?;
    let note = Note::new(69)?;
    state.next_block.store(64, Ordering::Release);
    midi.send(MidiEvent::Note(Edge::press(note)))?;
    let mut peak = 0.0_f64;
    for frame in 0..256 {
        output.apply_pending(&mut rack, frame, &mut { CONTROL_CAPACITY });
        let [sample, _] = rack.next_frame();
        if frame < 64 {
            assert!(sample.abs() < f64::EPSILON);
        }
        peak = peak.max(sample.abs());
    }
    assert!(peak > 0.1);

    sink.send(RackMessage::Note {
        frame: 256,
        input: NoteSource::Keys,
        edge: Edge::press(note),
    })?;
    midi.send(MidiEvent::Disconnect)?;
    let mut peak = 0.0_f64;
    for frame in 256..512 {
        output.apply_pending(&mut rack, frame, &mut { CONTROL_CAPACITY });
        peak = peak.max(rack.next_frame()[0].abs());
    }
    assert!(peak > 0.1, "The virtual key still owns the held note");

    sink.send(RackMessage::Note {
        frame: 512,
        input: NoteSource::Keys,
        edge: Edge::Off(note),
    })?;
    for frame in 512..896 {
        output.apply_pending(&mut rack, frame, &mut { CONTROL_CAPACITY });
        let [sample, _] = rack.next_frame();
        if frame >= 800 {
            assert!(sample.abs() < f64::EPSILON);
        }
    }
    Ok(())
}

struct SelectedInstrument<'a>(&'a mut AudioControls);

impl ControlSink for SelectedInstrument<'_> {
    fn publish(&mut self, command: &Command) -> Result<(), &'static str> {
        self.0.send(RackMessage::Configure(0, *command))
    }
}

#[test]
fn midi_wheels_follow_authored_routes_like_the_virtual_wheels() -> anyhow::Result<()> {
    let json = include_bytes!("../../tests/fixtures/starter.madinstrument");
    let document: InstrumentFile = serde_json::from_slice(json)?;
    let graph = document.graph()?;
    let Prepared::Keyboard(program) = graph.prepare() else {
        anyhow::bail!("Starter needs a keyboard input");
    };

    let (mut sink, mut reader) = control_queue(stream_state());
    let mut midi = sink
        .midi
        .take()
        .ok_or_else(|| anyhow::anyhow!("Missing MIDI ingress"))?;
    let rate = SampleRate::new(48_000).map_err(anyhow::Error::msg)?;
    sink.send(RackMessage::Slots(RackLayout::new(vec![0], rate, |_| {
        false
    })))
    .map_err(anyhow::Error::msg)?;
    let mut playback = RackPlayback::new(rate);
    let input = program
        .live_request(&[], None, graph.voices, graph.keyboard, Wheels::default())
        .map_err(anyhow::Error::msg)?;
    {
        let mut controller =
            Controller::new(SelectedInstrument(&mut sink), rate).map_err(anyhow::Error::msg)?;
        controller.submit(&input).map_err(anyhow::Error::msg)?;
    }
    sink.send(RackMessage::MidiTarget(Some(0)))
        .map_err(anyhow::Error::msg)?;
    midi.send(MidiEvent::Note(Edge::press(
        Note::new(60).map_err(anyhow::Error::msg)?,
    )))
    .map_err(anyhow::Error::msg)?;

    let instrument = crate::Instrument::from_json(json)?;
    let mut virtual_wheels = instrument.prepare(48_000)?;
    virtual_wheels.note_on(60)?;
    let mut level = 0.0_f64;
    for frame in 0..2400 {
        if frame == 480 {
            midi.send(MidiEvent::Bend(0.5))
                .map_err(anyhow::Error::msg)?;
            midi.send(MidiEvent::Modulation(0.75))
                .map_err(anyhow::Error::msg)?;
            virtual_wheels.play_notes(&[], 0.5, 0.75)?;
        }
        reader.apply_pending(&mut playback, frame, &mut { CONTROL_CAPACITY });
        let rendered = playback.next_frame();
        let virtual_frame = virtual_wheels.render_frame();
        assert_eq!(rendered.map(f64::to_bits), virtual_frame.map(f64::to_bits));
        level = level.max(rendered[0].abs());
    }
    assert!(level > 0.01);
    Ok(())
}

#[test]
fn pinned_midi_and_virtual_keys_target_different_instruments_with_sustain() -> anyhow::Result<()> {
    use crate::generator::VoiceOutput;

    let (mut sink, mut reader) = control_queue(stream_state());
    let mut midi = sink
        .midi
        .take()
        .ok_or_else(|| anyhow::anyhow!("Missing MIDI ingress"))?;
    let rate = SampleRate::new(48_000).map_err(anyhow::Error::msg)?;
    let mut rack = RackPlayback::new(rate);
    sink.send(RackMessage::Slots(RackLayout::new(
        vec![0, 1],
        rate,
        |_| false,
    )))
    .map_err(anyhow::Error::msg)?;
    for (id, pan) in [(0, -1.0), (1, 1.0)] {
        let control = Control {
            envelope: EnvelopeSettings::new(1.0, 1.0, 1.0, 1.0).map_err(anyhow::Error::msg)?,
            output: VoiceOutput::new(0.0, pan).map_err(anyhow::Error::msg)?,
            ..Control::default()
        };
        sink.send(RackMessage::Configure(
            id,
            Command::Live(LiveControl {
                layers: one_layer(control),
                ..LiveControl::default()
            }),
        ))
        .map_err(anyhow::Error::msg)?;
    }
    sink.send(RackMessage::MidiTarget(Some(0)))
        .map_err(anyhow::Error::msg)?;
    sink.send(RackMessage::Keyboard(Some(1)))
        .map_err(anyhow::Error::msg)?;
    let note = Note::new(69).map_err(anyhow::Error::msg)?;
    sink.send(RackMessage::Note {
        frame: 0,
        input: NoteSource::Keys,
        edge: Edge::press(note),
    })
    .map_err(anyhow::Error::msg)?;
    for event in [
        MidiEvent::Sustain(true),
        MidiEvent::Note(Edge::press(note)),
        MidiEvent::Note(Edge::Off(note)),
    ] {
        midi.send(event).map_err(anyhow::Error::msg)?;
    }
    let mut frame = 0;
    let mut measure = || {
        let mut result = [0.0_f64; 2];
        for local_frame in 0..512 {
            reader.apply_pending(&mut rack, frame, &mut { CONTROL_CAPACITY });
            let sample = rack.next_frame();
            frame += 1;
            if local_frame >= 288 {
                for (peak, sample) in result.iter_mut().zip(sample) {
                    *peak = peak.max(sample.abs());
                }
            }
        }
        result
    };
    let [left, right] = measure();
    assert!(
        left > 0.1 && right > 0.1,
        "Both sources should sound and MIDI should sustain"
    );

    sink.send(RackMessage::Keyboard(None))
        .map_err(anyhow::Error::msg)?;
    let [left, right] = measure();
    assert!(
        left > 0.1 && right < f64::EPSILON,
        "Changing selection releases the virtual keyboard only"
    );

    midi.send(MidiEvent::Sustain(false))
        .map_err(anyhow::Error::msg)?;
    assert!(measure().into_iter().all(|value| value < f64::EPSILON));

    midi.send(MidiEvent::Note(Edge::press(note)))
        .map_err(anyhow::Error::msg)?;
    assert!(measure()[0] > 0.1);
    sink.send(RackMessage::MidiTarget(Some(1)))
        .map_err(anyhow::Error::msg)?;
    assert!(
        measure().into_iter().all(|value| value < f64::EPSILON),
        "Changing the MIDI destination releases the old note"
    );
    midi.send(MidiEvent::Note(Edge::Off(note)))
        .map_err(anyhow::Error::msg)?;
    midi.send(MidiEvent::Note(Edge::press(note)))
        .map_err(anyhow::Error::msg)?;
    let [left, right] = measure();
    assert!(
        left < f64::EPSILON && right > 0.1,
        "The next physical key reaches the new instrument"
    );
    Ok(())
}

#[test]
fn velocity_scales_each_note_and_its_release() -> anyhow::Result<()> {
    use crate::{performance::Velocity, playback::Press};

    let play = |strength| -> anyhow::Result<Vec<f64>> {
        let (mut sink, mut reader) = control_queue(stream_state());
        let mut midi = sink
            .midi
            .take()
            .ok_or_else(|| anyhow::anyhow!("Missing MIDI ingress"))?;
        let rate = SampleRate::new(48_000).map_err(anyhow::Error::msg)?;
        let mut rack = RackPlayback::new(rate);
        sink.send(RackMessage::Slots(RackLayout::new(vec![0], rate, |_| {
            false
        })))
        .map_err(anyhow::Error::msg)?;
        sink.send(RackMessage::Configure(
            0,
            Command::Live(LiveControl::default()),
        ))
        .map_err(anyhow::Error::msg)?;
        sink.send(RackMessage::MidiTarget(Some(0)))
            .map_err(anyhow::Error::msg)?;
        let note = Note::new(69).map_err(anyhow::Error::msg)?;
        let velocity = Velocity::from_midi(strength)
            .ok_or_else(|| anyhow::anyhow!("Missing strike velocity"))?;
        midi.send(MidiEvent::Note(Edge::On(Press { note, velocity })))
            .map_err(anyhow::Error::msg)?;
        (0..2400)
            .map(|frame| {
                if frame == 1200 {
                    midi.send(MidiEvent::Note(Edge::Off(note)))
                        .map_err(anyhow::Error::msg)?;
                }
                reader.apply_pending(&mut rack, frame, &mut { CONTROL_CAPACITY });
                Ok(rack.next_frame()[0])
            })
            .collect()
    };
    let full = play(127)?;
    let soft = play(32)?;
    assert!(full[1500..].iter().any(|sample| sample.abs() > 0.01));
    assert!(
        full.into_iter()
            .zip(soft)
            .all(|(full, soft)| { (full * (32.0 / 127.0) - soft).abs() < 1e-12 })
    );
    Ok(())
}
