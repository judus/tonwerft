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
