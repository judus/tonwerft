use super::{ChannelMix, RackLayout, RackPlayback};
use crate::{
    generator::{Note, SampleRate},
    playback::{Command, Edge, LiveControl, Sequence, Step},
};

fn jam(rate: SampleRate) -> Result<RackPlayback, &'static str> {
    let mut player = RackPlayback::new(rate);
    player.replace_slots(RackLayout::new(vec![1, 2, 3], rate, |_| false));
    player.configure(1, &Command::Live(LiveControl::default()));
    player.configure(2, &Command::Live(LiveControl::default()));
    player.set_routes(3, [Some(1), None]);
    player.configure(
        3,
        &Command::Sequence(Sequence {
            playing: true,
            bpm: 120,
            steps: [Step {
                bass: Some(Note::new(36)?),
                kick: false,
            }; crate::sequencer::STEPS],
            bass: None,
            kick: None,
        }),
    );
    player.deliver(2, Edge::press(Note::new(69)?));
    player.set_channel_mix(
        1,
        ChannelMix {
            balance: -1.0,
            ..ChannelMix::default()
        },
    );
    player.set_channel_mix(
        2,
        ChannelMix {
            balance: 1.0,
            ..ChannelMix::default()
        },
    );
    Ok(player)
}

#[test]
fn mute_and_solo_mix_held_voices_without_interrupting_the_transport() -> Result<(), &'static str> {
    let rate = SampleRate::new(48_000)?;
    let mut rack = jam(rate)?;
    let mut reference = jam(rate)?;

    for _ in 0..2000 {
        assert_eq!(
            rack.next_frame().map(f64::to_bits),
            reference.next_frame().map(f64::to_bits)
        );
    }

    rack.set_channel_mix(
        2,
        ChannelMix {
            balance: 1.0,
            level: 0.5,
            solo: true,
            ..ChannelMix::default()
        },
    );
    rack.set_master_level(0.5);
    for _ in 0..240 {
        rack.next_frame();
        reference.next_frame();
    }
    let (mut left_peak, mut right_peak) = (0.0_f64, 0.0_f64);
    for _ in 0..600 {
        let [left, right] = rack.next_frame();
        let [ref_left, ref_right] = reference.next_frame();
        assert!(left.abs() < f64::EPSILON);
        assert!((right - ref_right * 0.25).abs() < f64::EPSILON);
        left_peak = left_peak.max(ref_left.abs());
        right_peak = right_peak.max(right.abs());
    }
    assert!(left_peak > 0.01 && right_peak > 0.01);

    rack.set_channel_mix(
        2,
        ChannelMix {
            balance: 1.0,
            muted: true,
            ..ChannelMix::default()
        },
    );
    rack.set_master_level(1.0);
    for _ in 0..4400 {
        rack.next_frame();
        reference.next_frame();
    }
    assert_eq!(rack.playhead(), Some((3, 1)));
    let mut bass_peak = 0.0_f64;
    for _ in 0..600 {
        let [left, right] = rack.next_frame();
        let [ref_left, _] = reference.next_frame();
        assert!(right.abs() < f64::EPSILON);
        assert!((left - ref_left).abs() < f64::EPSILON);
        bass_peak = bass_peak.max(left.abs());
    }
    assert!(bass_peak > 0.01);

    rack.set_channel_mix(
        2,
        ChannelMix {
            balance: 1.0,
            ..ChannelMix::default()
        },
    );
    let [_, previous] = rack.next_frame();
    assert!(previous.abs() < 0.002, "Unmute starts with a short fade");
    reference.next_frame();
    for _ in 1..240 {
        rack.next_frame();
        reference.next_frame();
    }
    let mut key_peak = 0.0_f64;
    for _ in 0..600 {
        let [_, right] = rack.next_frame();
        assert!((right - reference.next_frame()[1]).abs() < f64::EPSILON);
        key_peak = key_peak.max(right.abs());
    }
    assert!(
        key_peak > 0.01,
        "Unmute restores the note that was still held"
    );
    Ok(())
}

#[test]
fn an_inactive_solo_channel_does_not_silence_the_rack() -> Result<(), &'static str> {
    let mut rack = jam(SampleRate::new(48_000)?)?;
    let solo = ChannelMix {
        balance: 1.0,
        solo: true,
        ..ChannelMix::default()
    };
    rack.set_channel_mix(2, solo);
    for _ in 0..1200 {
        rack.next_frame();
    }
    assert!(rack.next_frame()[0].abs() < f64::EPSILON);

    rack.configure(2, &Command::Silence);
    // Slot 3 sends notes only. Even a saved solo on it should leave its destination audible.
    rack.set_channel_mix(3, solo);
    for _ in 0..240 {
        rack.next_frame();
    }
    let bass_peak = (0..600)
        .map(|_| rack.next_frame()[0].abs())
        .fold(0.0, f64::max);
    assert!(bass_peak > 0.01);
    Ok(())
}

#[test]
fn rack_inserts_follow_explicit_targets_and_keep_their_delay_history() -> Result<(), &'static str> {
    use super::effects::{EffectLayout, Id, Insert, Target};
    use crate::effects::{Kind, Settings};

    let rate = SampleRate::new(48_000)?;
    for target in [Target::Channel(2), Target::Master] {
        let mut wet = jam(rate)?;
        let mut dry = jam(rate)?;
        // The insert is before the fader, which starts with a short pan ramp.
        for _ in 0..512 {
            wet.next_frame();
            dry.next_frame();
        }
        let delay = Insert {
            id: Id::Rack(10),
            target,
            powered: true,
            settings: Settings {
                kind: Kind::Delay,
                knobs: [0.0, 0.0, 0.0, 1.0],
            },
        };
        let bypassed_reverb = Insert {
            id: Id::Rack(11),
            target: Target::Channel(1),
            powered: false,
            settings: Settings::new(Kind::Reverb),
        };
        wet.replace_effects(EffectLayout::prepare(&[delay], &[], rate));
        let mut source = Vec::new();
        for frame in 0_usize..2_000 {
            if frame == 350 {
                wet.replace_effects(EffectLayout::prepare(
                    &[delay, bypassed_reverb],
                    &[delay],
                    rate,
                ));
            }
            source.push(dry.next_frame());
            let delayed = frame
                .checked_sub(480)
                .map_or([0.0; 2], |index| source[index]);
            let left = if target == Target::Master {
                delayed[0]
            } else {
                source[frame][0]
            };
            let [wet_left, wet_right] = wet.next_frame();
            assert!(
                (wet_left - left).abs() < 1.0e-11,
                "{target:?} left at frame {frame}"
            );
            assert!(
                (wet_right - delayed[1]).abs() < 1.0e-11,
                "{target:?} right at frame {frame}"
            );
        }
        assert!(
            source
                .iter()
                .any(|frame| frame[0].abs() > 0.01 && frame[1].abs() > 0.01)
        );
    }
    Ok(())
}

#[test]
fn stopping_rack_tracks_preserves_a_live_note_on_the_same_instrument() -> Result<(), &'static str> {
    use super::NoteSource;
    use crate::sequencer::arrangement::{Arrangement, Track, Voice};

    let rate = SampleRate::new(48_000)?;
    let mut rack = RackPlayback::new(rate);
    rack.replace_slots(RackLayout::new(vec![1, 2], rate, |_| false));
    for id in [1, 2] {
        rack.configure(id, &Command::Live(LiveControl::default()));
    }
    rack.set_channel_mix(
        1,
        ChannelMix {
            balance: -1.0,
            ..ChannelMix::default()
        },
    );
    rack.set_channel_mix(
        2,
        ChannelMix {
            balance: 1.0,
            ..ChannelMix::default()
        },
    );
    let mut drum = Track::new(0, Voice::Drum { note: 38 }, Some(1));
    drum.banks[0][0].enabled = true;
    let mut bass = Track::new(1, Voice::Melodic, Some(2));
    bass.banks[0][0].enabled = true;
    let song = Arrangement {
        tracks: vec![drum, bass],
        ..Arrangement::default()
    };
    rack.set_transport(&song.plan(true)?);
    rack.set_keyboard(Some(2));
    let note = Note::new(36)?;
    rack.input_note(NoteSource::Keys, Edge::press(note));
    assert!((0..3_000).any(|_| {
        let [left, right] = rack.next_frame();
        left.abs() > 0.01 && right.abs() > 0.01
    }));
    rack.set_transport(&song.plan(false)?);
    assert!(rack.transport_playhead().is_none());
    for _ in 0..24_000 {
        rack.next_frame();
    }
    let mut still_live = false;
    for _ in 0..1_200 {
        let [left, right] = rack.next_frame();
        assert!(left.abs() < 1.0e-7);
        still_live |= right.abs() > 0.01;
    }
    assert!(still_live);
    rack.input_note(NoteSource::Keys, Edge::Off(note));
    for _ in 0..24_000 {
        rack.next_frame();
    }
    assert!(rack.next_frame().iter().all(|sample| sample.abs() < 1.0e-7));
    Ok(())
}

#[test]
fn the_shared_return_adds_only_wet_signal_and_channel_meters_are_post_fader()
-> Result<(), &'static str> {
    use super::effects::{EffectLayout, Id, Insert, Target};
    use crate::effects::{Kind, Settings};
    let rate = SampleRate::new(48_000)?;
    let make = || {
        let mut rack = RackPlayback::new(rate);
        let layout = RackLayout::new(vec![1], rate, |_| false);
        let tap = layout.meters().next().ok_or("Missing channel meter")?.1;
        rack.replace_slots(layout);
        rack.set_channel_mix(
            1,
            ChannelMix {
                level: 0.5,
                balance: -1.0,
                send: 1.0,
                ..ChannelMix::default()
            },
        );
        for _ in 0..300 {
            rack.next_frame();
        }
        rack.configure(1, &Command::Live(LiveControl::default()));
        rack.deliver(1, Edge::press(Note::new(60)?));
        Ok::<_, &'static str>((rack, tap))
    };
    let (mut dry, _) = make()?;
    let (mut rack, meter) = make()?;
    let effect = Insert {
        id: Id::Rack(5),
        target: Target::Return,
        powered: true,
        settings: Settings {
            kind: Kind::Delay,
            knobs: [0.0, 0.0, 0.0, 1.0],
        },
    };
    rack.replace_effects(EffectLayout::prepare(&[effect], &[], rate));
    let mut source = Vec::new();
    let mut expected_peak = 0.0_f64;
    let mut return_peak = 0.0_f64;
    for frame in 0_usize..1200 {
        let original = dry.next_frame()[0];
        source.push(original);
        let wet = frame.checked_sub(480).map_or(0.0, |i| source[i]);
        let [left, right] = rack.next_frame();
        assert!((left - original - wet).abs() < 1.0e-12);
        assert!(right.abs() < f64::EPSILON);
        expected_peak = expected_peak.max(original.abs());
        return_peak = return_peak.max(wet.abs());
    }
    let published_return = rack.publish_meters();
    let channels = meter.take();
    assert!((published_return[0] - return_peak).abs() < 1.0e-12);
    assert!((channels[0] - expected_peak).abs() < 1.0e-12);
    assert!(expected_peak > 0.01 && return_peak > 0.01);
    assert!(meter.take().iter().all(|peak| peak.abs() < f64::EPSILON));

    rack.set_effect(Insert {
        powered: false,
        ..effect
    });
    let mut difference = 0.0_f64;
    for _ in 0..16_000 {
        difference = (rack.next_frame()[0] - dry.next_frame()[0]).abs();
    }
    assert!(difference < 1.0e-7);
    Ok(())
}

#[test]
fn a_rack_compressor_uses_linked_gain_and_meters_applied_reduction_through_layout_changes()
-> anyhow::Result<()> {
    use super::effects::{EffectLayout, Id, Insert, Target};
    use crate::effects::{Kind, Settings};
    use anyhow::Context;

    let rate = SampleRate::new(48_000).map_err(anyhow::Error::msg)?;
    let mut dry = jam(rate).map_err(anyhow::Error::msg)?;
    let mut rack = jam(rate).map_err(anyhow::Error::msg)?;
    let compressor = Insert {
        id: Id::Rack(9),
        target: Target::Master,
        settings: Settings {
            kind: Kind::Compressor,
            knobs: [0.15, 0.75, 0.1, 0.43],
        },
        powered: true,
    };
    let layout = EffectLayout::prepare(&[compressor], &[], rate);
    let (id, tap) = layout.meters().next().context("Missing compressor meter")?;
    assert_eq!(id, compressor.id);
    rack.replace_effects(layout);
    let mut peak = 0.0_f64;
    for _ in 0..6_000 {
        let raw = dry.next_frame();
        let processed = rack.next_frame();
        assert!((processed[0] * raw[1] - processed[1] * raw[0]).abs() < 1.0e-12);
        for (after, before) in processed.into_iter().zip(raw) {
            if before.abs() > 1.0e-8 {
                peak = peak.max(1.0 - after / before);
            }
        }
    }
    assert!(peak > 0.1);
    rack.publish_meters();
    assert!((tap.take()[0] - peak).abs() < 1.0e-11);
    assert!(tap.take()[0].abs() < f64::EPSILON);

    let chorus = Insert {
        id: Id::Rack(8),
        target: Target::Channel(2),
        settings: Settings::new(Kind::Chorus),
        powered: false,
    };
    let next = EffectLayout::prepare(&[chorus, compressor], &[compressor], rate);
    assert!(next.meters().next().is_none());
    rack.replace_effects(next);
    for _ in 0..1_000 {
        rack.next_frame();
    }
    rack.publish_meters();
    assert!(tap.take()[0] > 0.1);

    rack.set_effect(Insert {
        powered: false,
        ..compressor
    });
    for _ in 0..25_000 {
        rack.next_frame();
    }
    rack.publish_meters();
    tap.take();
    for _ in 0..128 {
        rack.next_frame();
    }
    rack.publish_meters();
    assert!(tap.take()[0].abs() < f64::EPSILON);
    Ok(())
}
