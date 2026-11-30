use super::{Decoded, EvCtrl, EvNote, Event, EventType, MidiEvent, decode};
use crate::{generator::Note, playback::Edge};

#[test]
fn note_edges_keep_channel_and_zero_velocity_release() -> Result<(), &'static str> {
    let data = EvNote {
        channel: 3,
        note: 60,
        velocity: 96,
        ..EvNote::default()
    };
    let on = Event::new(EventType::Noteon, &data);
    let pitch = Note::new(60)?;
    assert_eq!(
        decode(&on, 3),
        Some(Decoded::Performance(MidiEvent::Note(Edge::On(
            crate::playback::Press {
                note: pitch,
                velocity: crate::performance::Velocity::from_midi(96).ok_or("Invalid velocity")?
            }
        ))))
    );
    assert_eq!(decode(&on, 0), None);
    let release = Event::new(EventType::Noteoff, &data);
    let silent_on = Event::new(
        EventType::Noteon,
        &EvNote {
            velocity: 0,
            ..data
        },
    );
    for release in [release, silent_on] {
        assert_eq!(
            decode(&release, 3),
            Some(Decoded::Performance(MidiEvent::Note(Edge::Off(pitch))))
        );
    }
    let invalid = Event::new(EventType::Noteon, &EvNote { note: 128, ..data });
    assert_eq!(decode(&invalid, 3), None);
    Ok(())
}

#[test]
fn wheels_normalize_endpoints_and_ignore_other_controls() {
    let decode_control = |kind, param, value| {
        decode(
            &Event::new(
                kind,
                &EvCtrl {
                    channel: 0,
                    param,
                    value,
                },
            ),
            0,
        )
    };
    for (input, expected) in [(-8192, -1.0), (0, 0.0), (8191, 1.0)] {
        assert_eq!(
            decode_control(EventType::Pitchbend, 0, input),
            Some(Decoded::Performance(MidiEvent::Bend(expected)))
        );
    }
    assert_eq!(decode_control(EventType::Pitchbend, 0, 8192), None);
    assert_eq!(
        decode_control(EventType::Controller, 1, 127),
        Some(Decoded::Performance(MidiEvent::Modulation(1.0)))
    );
    assert_eq!(
        decode_control(EventType::Controller, 1, 0),
        Some(Decoded::Performance(MidiEvent::Modulation(0.0)))
    );
    assert_eq!(
        decode_control(EventType::Controller, 7, 127),
        Some(Decoded::Control(crate::application::midi::ControlChange {
            number: 7,
            value: 127,
            presses: 0
        }))
    );
    assert_eq!(
        decode_control(EventType::Controller, 64, 64),
        Some(Decoded::Performance(MidiEvent::Sustain(true)))
    );
    assert_eq!(
        decode_control(EventType::Controller, 64, 63),
        Some(Decoded::Performance(MidiEvent::Sustain(false)))
    );
    assert_eq!(
        decode_control(EventType::Controller, 123, 0),
        Some(Decoded::Performance(MidiEvent::ReleaseNotes))
    );
}

#[test]
fn fast_switch_presses_survive_the_same_ui_batch_as_their_releases() {
    use super::ControllerInbox;
    use crate::application::midi::ControlChange;

    let inbox = ControllerInbox::default();
    let offer = |number, value| {
        inbox.receive(ControlChange {
            number,
            value,
            presses: 0,
        })
    };
    assert!(offer(21, 127));
    assert!(!offer(22, 42));
    for value in [100, 0, 127, 0] {
        assert!(!offer(21, value));
    }
    assert_eq!(
        inbox.take(),
        [
            ControlChange {
                number: 21,
                value: 0,
                presses: 2
            },
            ControlChange {
                number: 22,
                value: 42,
                presses: 0
            },
        ]
    );
    assert!(offer(21, 127));
    assert_eq!(inbox.take()[0].presses, 1);
    assert!(offer(21, 120));
    assert_eq!(inbox.take()[0].presses, 0);
    inbox.clear();
    assert!(offer(21, 127));
    assert_eq!(inbox.take()[0].presses, 1);
}
