use super::{ModuleSettings, Wheels};
use crate::application::audition::Patch;

fn compile(diagram: &super::Diagram) -> Result<Patch, &'static str> {
    diagram.graph.compile()
}
use crate::voice_graph::{Pitch, Stage};
use crate::{
    application::{ControlSink, Controller, VoiceRequest},
    generator::{Control, SampleRate, SoundGenerator},
    playback::Command,
    presentation::routing_sketch::{
        examples,
        model::{EditTarget, ModuleKind},
    },
};

fn remove_cables_matching(
    diagram: &mut super::Diagram,
    remove: impl Fn(&crate::instrument::Connection) -> bool,
) {
    for index in (0..diagram.graph.cables.len()).rev() {
        if remove(&diagram.graph.cables[index]) {
            diagram.remove(EditTarget::Cable(index));
        }
    }
}

fn prepare(diagram: &super::Diagram) -> Result<crate::application::audition::Voice, &'static str> {
    compile(diagram)?
        .prepare()?
        .layers
        .into_iter()
        .flatten()
        .next()
        .ok_or("Missing live layer")
}

#[derive(Default)]
struct LatestControl(Option<Control>);

impl ControlSink for &mut LatestControl {
    fn publish(&mut self, control: &Command) -> Result<(), &'static str> {
        let Command::Live(control) = control else {
            return Err("Expected a live voice in this test");
        };
        self.0 = control.layers[0];
        Ok(())
    }
}

fn prepare_control(request: &VoiceRequest, rate: SampleRate) -> Result<Control, &'static str> {
    let mut output = LatestControl::default();
    Controller::new(&mut output, rate)?.update(
        &crate::playback::one_layer(*request),
        crate::playback::Voicing::Mono,
        crate::playback::KeyboardLayout::default(),
    )?;
    output.0.ok_or("Missing voice control")
}

fn start_voice(request: &VoiceRequest) -> Result<(SoundGenerator, Control), &'static str> {
    let sample_rate = SampleRate::new(48_000)?;
    let control = prepare_control(request, sample_rate)?;
    let mut voice = SoundGenerator::new(sample_rate);
    voice.apply(&control);
    Ok((voice, control))
}

fn render(request: &VoiceRequest) -> Result<(usize, f64, f64), &'static str> {
    let (mut voice, control) = start_voice(request)?;
    for _ in 0..24_000 {
        voice.next_sample();
    }
    let mut previous = voice.next_sample();
    let mut crossings = 0;
    let mut peak = 0.0_f64;
    let mut brightness = 0.0_f64;
    for _ in 0..48_000 {
        let sample = voice.next_sample();
        if previous <= 0.0 && sample > 0.0 {
            crossings += 1;
        }
        peak = peak.max(sample.abs());
        brightness += (sample - previous).powi(2);
        previous = sample;
    }
    voice.apply(&Control {
        note: None,
        ..control
    });
    for _ in 0..24_000 {
        voice.next_sample();
    }
    assert!(voice.next_sample().abs() < f64::EPSILON);
    Ok((crossings, peak, brightness))
}

#[test]
fn a_saved_pwm_cable_changes_the_held_note_and_shares_its_lfo_signal() -> anyhow::Result<()> {
    use super::super::{instrument_file, model::Endpoint};

    let patch = examples::pulse_width();
    let directory = tempfile::tempdir()?;
    let destination = directory.path().join("pwm.madinstrument");
    instrument_file::save(&patch, &destination)?;
    let mut patch = instrument_file::load(&destination)?;
    let find = |kind| patch.nodes().position(|node| node.kind() == kind);
    let lfo = find(ModuleKind::Lfo).ok_or_else(|| anyhow::anyhow!("Missing LFO"))?;
    let oscillator =
        find(ModuleKind::Oscillator).ok_or_else(|| anyhow::anyhow!("Missing oscillator"))?;
    let filter = find(ModuleKind::Filter).ok_or_else(|| anyhow::anyhow!("Missing filter"))?;
    let pwm = patch
        .connection(
            Endpoint { node: lfo, port: 0 },
            Endpoint {
                node: oscillator,
                port: 3,
            },
        )
        .ok_or_else(|| anyhow::anyhow!("Missing PWM cable"))?;

    let request = |patch: &super::Diagram| prepare(patch)?.request(Some(69), Wheels::default());
    let (mut modulated, _) =
        start_voice(&request(&patch).map_err(anyhow::Error::msg)?).map_err(anyhow::Error::msg)?;
    let amount = patch.graph.cables[pwm]
        .amount
        .as_mut()
        .ok_or_else(|| anyhow::anyhow!("Missing amount"))?;
    assert_eq!(amount.value.to_bits(), 30.0_f32.to_bits());
    amount.value = 0.0;
    let (mut square, _) =
        start_voice(&request(&patch).map_err(anyhow::Error::msg)?).map_err(anyhow::Error::msg)?;
    for _ in 0..12_000 {
        modulated.next_sample();
        square.next_sample();
    }
    let difference = (0..6000)
        .map(|_| (modulated.next_sample() - square.next_sample()).powi(2))
        .sum::<f64>()
        / 6000.0;
    assert!(difference.sqrt() > 0.03);

    examples::route(&mut patch, (lfo, 0), (filter, 1), Some(1.0));
    let request = request(&patch).map_err(anyhow::Error::msg)?;
    let mut modulations = request.graph.nodes().filter_map(|node| match node.stage {
        Stage::Oscillator {
            width_modulation, ..
        } => width_modulation.first_source(),
        Stage::Filter {
            cutoff_modulation, ..
        } => cutoff_modulation.first_source(),
        _ => None,
    });
    let width = modulations
        .next()
        .ok_or_else(|| anyhow::anyhow!("Missing compiled PWM"))?;
    let cutoff = modulations
        .next()
        .ok_or_else(|| anyhow::anyhow!("Missing compiled filter modulation"))?;
    assert_eq!(width, cutoff);
    assert_eq!(
        request
            .graph
            .nodes()
            .filter(|node| matches!(node.stage, Stage::Lfo { .. }))
            .count(),
        1
    );
    Ok(())
}

#[test]
fn starter_renders_notes_and_both_wheels_then_releases() -> Result<(), &'static str> {
    let patch = examples::starter();
    let voice = prepare(&patch)?;
    let (crossings, peak, closed) = render(&voice.request(Some(69), Wheels::default())?)?;
    assert!((439..=441).contains(&crossings));
    assert!((0.05..0.25).contains(&peak));
    let (bent, _, _) = render(&voice.request(
        Some(69),
        Wheels {
            bend: 1.0,
            modulation: 0.0,
        },
    )?)?;
    assert!((493..=495).contains(&bent));
    let (_, _, open) = render(&voice.request(
        Some(69),
        Wheels {
            bend: 0.0,
            modulation: 1.0,
        },
    )?)?;
    assert!(open > closed * 2.0);
    Ok(())
}

fn sweep_brightness(request: &VoiceRequest) -> Result<(f64, f64), &'static str> {
    let (mut voice, _) = start_voice(request)?;
    let mut bright = 0.0;
    let mut dark = 0.0;
    let mut previous = voice.next_sample();
    for frame in 1..60_000 {
        let sample = voice.next_sample();
        let energy = (sample - previous).powi(2);
        if (13_500..16_500).contains(&frame) {
            bright += energy;
        }
        if (43_500..46_500).contains(&frame) {
            dark += energy;
        }
        previous = sample;
    }
    Ok((bright, dark))
}

#[test]
fn starter_sweeps_a_held_note_with_the_wheel_and_stops_sweeping_when_disconnected()
-> Result<(), &'static str> {
    let mut diagram = examples::starter();
    let voice = prepare(&diagram)?;
    let (bright, dark) = sweep_brightness(&voice.request(Some(69), Wheels::default())?)?;
    assert!(bright > dark * 3.0);
    let (raised_peak, raised_trough) = sweep_brightness(&voice.request(
        Some(69),
        Wheels {
            modulation: 0.5,
            ..Wheels::default()
        },
    )?)?;
    assert!(raised_trough > dark * 2.0);
    assert!(raised_peak > raised_trough * 2.0);

    let sweep_cable = diagram
        .graph
        .cables
        .iter()
        .position(|cable| diagram.node(cable.source.node).kind() == ModuleKind::Lfo)
        .ok_or("Missing cutoff sweep cable")?;
    diagram.remove(EditTarget::Cable(sweep_cable));
    let voice = prepare(&diagram)?;
    let (first, second) = sweep_brightness(&voice.request(Some(69), Wheels::default())?)?;
    assert!((0.9..1.1).contains(&(first / second)));
    let (opened, _) = sweep_brightness(&voice.request(
        Some(69),
        Wheels {
            modulation: 0.5,
            ..Wheels::default()
        },
    )?)?;
    assert!(opened > first * 2.0);
    Ok(())
}

#[test]
fn filter_knobs_round_trip_and_wheel_only_modulates_cutoff() -> anyhow::Result<()> {
    let mut patch = examples::starter();
    let filter = patch
        .graph
        .modules
        .iter_mut()
        .find_map(|module| match module {
            ModuleSettings::Filter(filter) => Some(filter),
            _ => None,
        });
    let Some(filter) = filter else {
        anyhow::bail!("Missing low-pass module")
    };
    filter.cutoff = 1.0 / 3.0;
    filter.resonance = 0.75;
    let directory = tempfile::tempdir()?;
    let destination = directory.path().join("cutoff.madinstrument");
    super::super::instrument_file::save(&patch, &destination)?;
    let restored = super::super::instrument_file::load(&destination)?;
    let voice = prepare(&restored).map_err(anyhow::Error::msg)?;
    for (modulation, expected_hz) in [(0.0, 200.0), (0.5, 400.0), (1.0, 800.0)] {
        let voice = voice
            .request(
                Some(69),
                Wheels {
                    bend: 0.0,
                    modulation,
                },
            )
            .map_err(anyhow::Error::msg)?;
        let filter = voice
            .graph
            .nodes()
            .find_map(|node| match node.stage {
                Stage::Filter { settings, .. } => Some(settings),
                _ => None,
            })
            .ok_or_else(|| anyhow::anyhow!("Missing played filter"))?;
        let modulated_cutoff = filter.cutoff_hz * voice.wheels.offset(filter.wheel_depths).exp2();
        assert!((modulated_cutoff - expected_hz).abs() < 0.001);
        assert!((filter.resonance - 0.75).abs() < f32::EPSILON);
    }
    Ok(())
}

#[derive(Default)]
struct JamSink(Option<Command>);

impl ControlSink for &mut JamSink {
    fn publish(&mut self, command: &Command) -> Result<(), &'static str> {
        self.0 = Some(*command);
        Ok(())
    }
}

fn jam_command(
    diagram: &super::Diagram,
    playing: bool,
    rate: SampleRate,
) -> Result<Command, &'static str> {
    let jam = compile(diagram)?.prepare_jam()?;
    let ModuleSettings::Sequencer(pattern) = diagram.graph.modules[jam.sequencer] else {
        return Err("Missing sequencer in jam example");
    };
    let request = jam.request(pattern, playing, Wheels::default())?;
    let mut sink = JamSink::default();
    Controller::new(&mut sink, rate)?.update_sequence(&request)?;
    sink.0.ok_or("Missing sequenced playback command")
}

#[test]
fn jam_mixes_two_independently_triggered_voices() -> Result<(), &'static str> {
    use crate::playback::Playback;
    let mut diagram = examples::jam();
    let rate = SampleRate::new(48_000)?;
    let Command::Sequence(mix) = jam_command(&diagram, true, rate)? else {
        return Err("Expected sequenced playback");
    };
    assert!(mix.bass.is_some());
    assert!(mix.kick.is_some_and(|kick| kick.graph.nodes().any(|node| {
        matches!(node.stage, Stage::Oscillator { settings: osc, .. } if matches!(osc.pitch, Pitch::Sweep(_)))
    })));

    let mut total = Playback::new(rate);
    total.apply(&Command::Sequence(mix));
    let mixer_cable = diagram
        .graph
        .cables
        .iter()
        .position(|cable| {
            cable.target.port == 0 && diagram.node(cable.target.node).kind() == ModuleKind::Mixer
        })
        .ok_or("Missing bass mixer cable")?;
    diagram.remove(EditTarget::Cable(mixer_cable));
    let mut kick = Playback::new(rate);
    kick.apply(&jam_command(&diagram, true, rate)?);
    let mut bass = Playback::new(rate);
    bass.apply(&Command::Sequence(crate::playback::Sequence {
        kick: None,
        ..mix
    }));
    let mut bass_peak = 0.0_f64;
    let mut kick_peak = 0.0_f64;
    for _ in 0..6000 {
        let bass_sample = bass.next_frame()[0];
        let kick_sample = kick.next_frame()[0];
        let summed = total.next_frame()[0];
        assert!((summed - (bass_sample + kick_sample)).abs() < 1e-12);
        bass_peak = bass_peak.max(bass_sample.abs());
        kick_peak = kick_peak.max(kick_sample.abs());
    }
    assert!(bass_peak > 0.03);
    assert!(kick_peak > 0.10);
    Ok(())
}

#[test]
fn kick_step_edits_wait_for_the_next_pass_and_stop_clears_the_playhead() -> Result<(), &'static str>
{
    use crate::playback::Playback;
    let mut diagram = examples::jam();
    let rate = SampleRate::new(48_000)?;
    let jam = compile(&diagram)?.prepare_jam()?;
    let ModuleSettings::Sequencer(pattern) = &mut diagram.graph.modules[jam.sequencer] else {
        return Err("Missing sequencer");
    };
    for step in &mut pattern.bass {
        step.enabled = false;
    }
    pattern.kick.fill(false);
    let mut engine = Playback::new(rate);
    engine.apply(&jam_command(&diagram, true, rate)?);

    for _ in 0..1000 {
        assert!(engine.next_frame()[0].abs() < f64::EPSILON);
    }
    assert_eq!(engine.playhead(), Some(0));
    let ModuleSettings::Sequencer(pattern) = &mut diagram.graph.modules[jam.sequencer] else {
        return Err("Missing sequencer");
    };
    pattern.kick[0] = true;
    engine.apply(&jam_command(&diagram, true, rate)?);
    assert!((1000..96_000).all(|_| engine.next_frame()[0].abs() < f64::EPSILON));
    assert!((0..200).any(|_| engine.next_frame()[0].abs() > 0.02));
    assert_eq!(engine.playhead(), Some(0));
    engine.apply(&jam_command(&diagram, false, rate)?);
    assert_eq!(engine.playhead(), None);
    for _ in 0..6000 {
        engine.next_frame();
    }
    assert!(engine.next_frame()[0].abs() < f64::EPSILON);
    Ok(())
}

#[test]
fn muted_bass_pitch_edits_play_when_reenabled_on_the_next_pass() -> Result<(), &'static str> {
    use crate::{generator::Note, playback::Playback, sequencer::BassStep};

    let mut diagram = examples::jam();
    let rate = SampleRate::new(48_000)?;
    let sequencer = compile(&diagram)?.prepare_jam()?.sequencer;
    let ModuleSettings::Sequencer(pattern) = &mut diagram.graph.modules[sequencer] else {
        return Err("Missing sequencer");
    };
    pattern.bass.fill(BassStep {
        note: 36,
        enabled: false,
    });
    pattern.bass[0].note = 43;
    pattern.kick.fill(false);

    let mut engine = Playback::new(rate);
    engine.apply(&jam_command(&diagram, true, rate)?);
    assert!((0..1000).all(|_| engine.next_frame()[0].abs() < f64::EPSILON));

    let ModuleSettings::Sequencer(pattern) = &mut diagram.graph.modules[sequencer] else {
        return Err("Missing sequencer");
    };
    pattern.bass[0].enabled = true;
    let Command::Sequence(sequence) = jam_command(&diagram, true, rate)? else {
        return Err("Expected sequenced playback");
    };
    assert_eq!(sequence.steps[0].bass, Some(Note::new(43)?));
    engine.apply(&Command::Sequence(sequence));

    assert!((1000..96_000).all(|_| engine.next_frame()[0].abs() < f64::EPSILON));
    assert!((0..2000).any(|_| engine.next_frame()[0].abs() > 0.03));
    assert_eq!(engine.playhead(), Some(0));
    Ok(())
}

fn start_keyboard(
    diagram: &super::Diagram,
    notes: &[u8],
) -> Result<crate::playback::Playback, &'static str> {
    use crate::playback::{LIVE_KEYS, Playback, Voicing};

    struct RenderSink<'a>(&'a mut Playback);
    impl ControlSink for RenderSink<'_> {
        fn publish(&mut self, command: &Command) -> Result<(), &'static str> {
            self.0.apply(command);
            Ok(())
        }
    }

    let layers = compile(diagram)?
        .prepare()?
        .request(None, Wheels::default())?;
    let mut keys = [None; LIVE_KEYS];
    for (key, &note) in keys.iter_mut().zip(notes) {
        *key = Some(note);
    }
    let rate = SampleRate::new(48_000)?;
    let mut playback = Playback::new(rate);
    Controller::new(RenderSink(&mut playback), rate)?.update(
        &layers,
        Voicing::Poly(diagram.graph.voices, keys),
        diagram.graph.keyboard,
    )?;
    Ok(playback)
}

fn separate_layers_by_channel(diagram: &mut super::Diagram) {
    for (view, module) in diagram.node_views.iter().zip(&mut diagram.graph.modules) {
        if let ModuleSettings::LevelPan { pan, .. } = module {
            *pan = if view.title.starts_with("XM 1") {
                0.0
            } else {
                1.0
            };
        }
    }
}

#[test]
fn keyboard_split_routes_the_boundary_note_right_and_plays_both_halves() -> anyhow::Result<()> {
    use super::super::instrument_file;
    use crate::playback::{KeyboardLayout, KeyboardMode};

    let mut diagram = examples::xm_stack();
    diagram.graph.keyboard = KeyboardLayout {
        mode: KeyboardMode::Split,
        split_at: 62,
        ..KeyboardLayout::default()
    };
    separate_layers_by_channel(&mut diagram);
    let directory = tempfile::tempdir()?;
    let destination = directory.path().join("split.madinstrument");
    instrument_file::save(&diagram, &destination)?;
    let restored = instrument_file::load(&destination)?;
    assert_eq!(restored.graph.keyboard, diagram.graph.keyboard);

    let mut lower = start_keyboard(&restored, &[60]).map_err(anyhow::Error::msg)?;
    let mut upper = start_keyboard(&restored, &[62]).map_err(anyhow::Error::msg)?;
    let mut both = start_keyboard(&restored, &[60, 62]).map_err(anyhow::Error::msg)?;
    let (mut left_peak, mut right_peak) = (0.0_f64, 0.0_f64);
    for _ in 0..12_000 {
        let [left, right] = both.next_frame();
        let [lower_left, lower_right] = lower.next_frame();
        let [upper_left, upper_right] = upper.next_frame();
        assert!(lower_right.abs() < f64::EPSILON && upper_left.abs() < f64::EPSILON);
        assert!((left - lower_left).abs() < 1e-12 && (right - upper_right).abs() < 1e-12);
        left_peak = left_peak.max(left.abs());
        right_peak = right_peak.max(right.abs());
    }
    assert!(
        left_peak > 0.008 && right_peak > 0.008,
        "Expected a note in both zones, got peaks of {left_peak} and {right_peak}"
    );
    Ok(())
}

#[test]
fn keyboard_stack_keeps_layer_settings_independent_during_chords() -> anyhow::Result<()> {
    use super::super::{examples, instrument_file};

    let mut diagram = examples::xm_stack();
    for (index, node) in diagram.nodes().enumerate() {
        assert!(
            diagram
                .nodes()
                .take(index)
                .all(|other| !other.rect().intersects(node.rect()))
        );
    }
    separate_layers_by_channel(&mut diagram);
    let directory = tempfile::tempdir()?;
    let destination = directory.path().join("stack.madinstrument");
    instrument_file::save(&diagram, &destination)?;
    let mut diagram = instrument_file::load(&destination)?;
    let chord = [60, 64, 67];
    let mut original = start_keyboard(&diagram, &chord).map_err(anyhow::Error::msg)?;
    let filter = diagram
        .nodes()
        .position(|node| node.title == "XM 2 · Filter")
        .ok_or_else(|| anyhow::anyhow!("Missing XM 2 filter"))?;
    let ModuleSettings::Filter(settings) = &mut diagram.graph.modules[filter] else {
        anyhow::bail!("Expected a filter");
    };
    settings.cutoff = 0.12;
    let mut edited = start_keyboard(&diagram, &chord).map_err(anyhow::Error::msg)?;
    let (mut left_peak, mut right_peak, mut difference) = (0.0_f64, 0.0_f64, 0.0_f64);
    for _ in 0..12_000 {
        let [left, right] = original.next_frame();
        let [edited_left, edited_right] = edited.next_frame();
        assert_eq!(left.to_bits(), edited_left.to_bits());
        left_peak = left_peak.max(left.abs());
        right_peak = right_peak.max(right.abs());
        difference = difference.max((right - edited_right).abs());
    }
    assert!(left_peak > 0.02 && right_peak > 0.02 && difference > 0.02);
    Ok(())
}

#[test]
fn the_single_xm_voice_can_mix_two_oscillators_and_filter_either_branch() -> anyhow::Result<()> {
    use super::super::{instrument_file, model::Endpoint};

    let mut patch = examples::xm_voice();
    let index_of = |kind| patch.nodes().position(|node| node.kind() == kind);
    let filter = index_of(ModuleKind::Filter).ok_or_else(|| anyhow::anyhow!("Missing filter"))?;
    let mixer = index_of(ModuleKind::MonoMixer).ok_or_else(|| anyhow::anyhow!("Missing mixer"))?;
    let amp = index_of(ModuleKind::LevelPan).ok_or_else(|| anyhow::anyhow!("Missing amplifier"))?;
    let pulse = patch
        .nodes()
        .position(|node| node.title == "Pulse oscillator")
        .ok_or_else(|| anyhow::anyhow!("Missing pulse oscillator"))?;
    let ModuleSettings::Filter(settings) = &mut patch.graph.modules[filter] else {
        anyhow::bail!("Expected filter settings");
    };
    settings.cutoff = 1.0 / 3.0;

    let directory = tempfile::tempdir()?;
    let destination = directory.path().join("instrument.madinstrument");
    instrument_file::save(&patch, &destination)?;
    let mut patch = instrument_file::load(&destination)?;
    let request = prepare(&patch)
        .and_then(|voice| voice.request(Some(69), Wheels::default()))
        .map_err(anyhow::Error::msg)?;
    let modulated: Vec<_> = request
        .graph
        .nodes()
        .filter_map(|node| match node.stage {
            Stage::Oscillator {
                width_modulation, ..
            } if width_modulation.first_source().is_some() => Some(node.id),
            _ => None,
        })
        .collect();
    assert_eq!(modulated, [pulse]);
    let cutoff_source = request
        .graph
        .nodes()
        .find_map(|node| match node.stage {
            Stage::Filter {
                cutoff_modulation, ..
            } => cutoff_modulation.first_source(),
            _ => None,
        })
        .ok_or_else(|| anyhow::anyhow!("Missing filter envelope route"))?;
    assert!(
        request
            .graph
            .nodes()
            .nth(cutoff_source)
            .is_some_and(|node| matches!(node.stage, Stage::Envelope(_)))
    );
    let brightness = |patch: &super::Diagram| {
        let request = prepare(patch)?.request(Some(69), Wheels::default())?;
        render(&request).map(|(_, _, brightness)| brightness)
    };
    let filtered = brightness(&patch).map_err(anyhow::Error::msg)?;
    let ModuleSettings::MonoMixer(gains) = &mut patch.graph.modules[mixer] else {
        anyhow::bail!("Expected mono mixer settings");
    };
    let original_gain = gains[1];
    gains[1] = 0.0;
    let one_oscillator = brightness(&patch).map_err(anyhow::Error::msg)?;
    assert!((one_oscillator / filtered - 1.0).abs() > 0.05);
    if let ModuleSettings::MonoMixer(gains) = &mut patch.graph.modules[mixer] {
        gains[1] = original_gain;
    }

    for (source, target, input) in [(pulse, mixer, 1), (filter, amp, 0), (mixer, filter, 0)] {
        let cable = patch
            .connection(
                Endpoint {
                    node: source,
                    port: 0,
                },
                Endpoint {
                    node: target,
                    port: input,
                },
            )
            .ok_or_else(|| anyhow::anyhow!("Missing cable to rewire"))?;
        patch.remove(EditTarget::Cable(cable));
    }
    for (source, target) in [
        ((pulse, 0), (filter, 0)),
        ((filter, 0), (mixer, 1)),
        ((mixer, 0), (amp, 0)),
    ] {
        examples::route(&mut patch, source, target, None);
    }
    let one_filtered = brightness(&patch).map_err(anyhow::Error::msg)?;
    assert!(one_filtered > 5.0 * filtered);
    Ok(())
}

#[test]
fn the_xm_voice_can_mix_noise_and_pan_its_output() -> anyhow::Result<()> {
    use crate::playback::Playback;

    let mut patch = examples::xm_voice();
    let mixer = patch
        .nodes()
        .position(|node| node.kind() == ModuleKind::MonoMixer)
        .ok_or_else(|| anyhow::anyhow!("Missing the voice mixer"))?;
    let ModuleSettings::MonoMixer(gains) = &mut patch.graph.modules[mixer] else {
        anyhow::bail!("Expected the voice mixer");
    };
    *gains = [0.0, 0.0, 0.5];
    let output = patch
        .graph
        .modules
        .iter_mut()
        .find(|module| module.kind() == ModuleKind::LevelPan)
        .ok_or_else(|| anyhow::anyhow!("Missing the stereo output"))?;
    let ModuleSettings::LevelPan { pan, .. } = output else {
        anyhow::bail!("Expected the stereo output");
    };
    *pan = 1.0;
    let rate = SampleRate::new(48_000).map_err(anyhow::Error::msg)?;
    let request = prepare(&patch)
        .and_then(|voice| voice.request(Some(69), Wheels::default()))
        .map_err(anyhow::Error::msg)?;
    let control = prepare_control(&request, rate).map_err(anyhow::Error::msg)?;
    let mut device = Playback::new(rate);
    device.apply(&Command::Live(crate::playback::LiveControl {
        layers: crate::playback::one_layer(control),
        ..Default::default()
    }));
    let mut right_peak = 0.0_f64;
    for _ in 0..24_000 {
        let [left, right] = device.next_frame();
        assert!(left.abs() < f64::EPSILON);
        right_peak = right_peak.max(right.abs());
    }
    assert!((0.05..0.5).contains(&right_peak));
    Ok(())
}

#[test]
fn the_xm_pitch_envelope_sweeps_the_synced_tone_then_settles() -> anyhow::Result<()> {
    use super::super::instrument_file;
    use crate::application::audition::OSCILLATOR_PITCH_OFFSET_INPUT;

    let patch = examples::xm_voice();
    let directory = tempfile::tempdir()?;
    let destination = directory.path().join("sync-sweep.madinstrument");
    instrument_file::save(&patch, &destination)?;
    let mut restored = instrument_file::load(&destination)?;
    let sweep = restored
        .graph
        .cables
        .iter()
        .position(|cable| {
            cable.target.port == OSCILLATOR_PITCH_OFFSET_INPUT
                && restored.node(cable.source.node).kind() == ModuleKind::Envelope
        })
        .ok_or_else(|| anyhow::anyhow!("Expected the pitch envelope cable in the 2-XM voice"))?;
    let envelope = restored.graph.cables[sweep].source.node;
    let request = |patch: &super::Diagram| {
        prepare(patch)
            .and_then(|voice| voice.request(Some(69), Wheels::default()))
            .map_err(anyhow::Error::msg)
    };
    let amount = restored.graph.cables[sweep]
        .amount
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("Missing sweep amount"))?;
    assert_eq!(amount.value.to_bits(), 24.0_f32.to_bits());
    let (mut swept, _) = start_voice(&request(&restored)?).map_err(anyhow::Error::msg)?;

    restored.graph.cables[sweep]
        .amount
        .as_mut()
        .ok_or_else(|| anyhow::anyhow!("Missing sweep amount"))?
        .value = 0.0;
    let (mut flat, _) = start_voice(&request(&restored)?).map_err(anyhow::Error::msg)?;
    let mut distance = || (swept.next_sample() - flat.next_sample()).powi(2);
    let sweep_energy = (0..19_200).map(|_| distance()).sum::<f64>() / 19_200.0;
    assert!(sweep_energy > 0.0001);
    for _ in 19_200..33_600 {
        distance();
    }
    let settled_energy = (0..1200).map(|_| distance()).sum::<f64>() / 1200.0;
    assert!(settled_energy < 1e-12);

    remove_cables_matching(&mut restored, |cable| cable.target.node == envelope);
    assert_eq!(
        prepare(&restored).err(),
        Some("Modulation and amplitude Envelopes must share a gate.")
    );
    Ok(())
}

#[test]
fn hard_sync_anchors_the_pulse_to_an_oscillator_outside_the_audio_mix() -> anyhow::Result<()> {
    use super::super::instrument_file;
    use crate::application::audition::{OSCILLATOR_CYCLE_OUTPUT, OSCILLATOR_SYNC_INPUT};

    let mut patch = examples::xm_voice();
    let sync = patch
        .graph
        .cables
        .iter()
        .position(|cable| {
            cable.source.port == OSCILLATOR_CYCLE_OUTPUT
                && cable.target.port == OSCILLATOR_SYNC_INPUT
        })
        .ok_or_else(|| anyhow::anyhow!("Missing hard sync connection in the 2-XM voice"))?;
    let connection = &patch.graph.cables[sync];
    let (saw, pulse) = (connection.source.node, connection.target.node);
    let directory = tempfile::tempdir()?;
    let destination = directory.path().join("hard-sync.madinstrument");
    instrument_file::save(&patch, &destination)?;
    patch = instrument_file::load(&destination)?;

    // Hear only the pulse and freeze PWM so the waveform can repeat exactly.
    remove_cables_matching(&mut patch, |cable| {
        (cable.source.node == saw && cable.source.port == 0)
            || (cable.target.node == pulse && cable.target.port == 3)
    });
    let period_error = |voice: &mut SoundGenerator| {
        for _ in 0..24_000 {
            voice.next_sample();
        }
        // 1200 samples equal 11 cycles of the 440 Hz saw at 48 kHz.
        let first: Vec<_> = (0..1200).map(|_| voice.next_sample()).collect();
        assert!(first.iter().any(|sample| sample.abs() > 0.05));
        first
            .into_iter()
            .map(|sample| (sample - voice.next_sample()).powi(2))
            .sum::<f64>()
            / 1200.0
    };
    let request = |patch: &super::Diagram| {
        prepare(patch)
            .and_then(|voice| voice.request(Some(69), Wheels::default()))
            .map_err(anyhow::Error::msg)
    };
    let (mut voice, enabled) = start_voice(&request(&patch)?).map_err(anyhow::Error::msg)?;
    assert!(period_error(&mut voice) < 1e-10);

    let ModuleSettings::Oscillator(receiver) = &mut patch.graph.modules[pulse] else {
        anyhow::bail!("Expected a sync receiver");
    };
    receiver.sync_enabled = false;
    instrument_file::save(&patch, &destination)?;
    patch = instrument_file::load(&destination)?;
    let rate = SampleRate::new(48_000).map_err(anyhow::Error::msg)?;
    let bypassed = prepare_control(&request(&patch)?, rate).map_err(anyhow::Error::msg)?;
    assert!(enabled.graph.same_topology(&bypassed.graph));
    voice.apply(&bypassed);
    assert!(period_error(&mut voice) > 1e-3);
    voice.apply(&enabled);
    assert!(period_error(&mut voice) < 1e-10);

    examples::route(
        &mut patch,
        (pulse, OSCILLATOR_CYCLE_OUTPUT),
        (saw, OSCILLATOR_SYNC_INPUT),
        None,
    );
    assert_eq!(
        prepare(&patch).err(),
        Some("Instrument connections form a cycle")
    );
    remove_cables_matching(&mut patch, |cable| {
        cable.target.port == OSCILLATOR_SYNC_INPUT
    });
    let (mut disconnected, _) = start_voice(&request(&patch)?).map_err(anyhow::Error::msg)?;
    assert!(period_error(&mut disconnected) > 1e-3);
    Ok(())
}

#[test]
fn instrument_compiler_rejects_connected_audio_cycles() -> Result<(), &'static str> {
    use super::super::model::Endpoint;

    let mut patch = examples::xm_voice();
    let find = |kind| patch.nodes().position(|node| node.kind() == kind);
    let filter = find(ModuleKind::Filter).ok_or("Missing filter")?;
    let mixer = find(ModuleKind::MonoMixer).ok_or("Missing mono mixer")?;
    let square = patch
        .nodes()
        .position(|node| node.title == "Pulse oscillator")
        .ok_or("Missing pulse oscillator")?;
    let cable = patch
        .connection(
            Endpoint {
                node: square,
                port: 0,
            },
            Endpoint {
                node: mixer,
                port: 1,
            },
        )
        .ok_or("Missing pulse oscillator cable")?;
    patch.remove(EditTarget::Cable(cable));
    examples::route(&mut patch, (filter, 0), (mixer, 1), None);

    assert_eq!(
        prepare(&patch).err(),
        Some("Instrument connections form a cycle")
    );
    Ok(())
}

#[test]
fn oscillator_transpose_raises_keyboard_and_fixed_pitch_by_a_fifth() -> Result<(), &'static str> {
    use super::super::model::ModuleSettings;

    let mut patch = examples::starter();
    let Some(oscillator) = patch
        .graph
        .modules
        .iter_mut()
        .find_map(|module| match module {
            ModuleSettings::Oscillator(oscillator) => Some(oscillator),
            _ => None,
        })
    else {
        return Err("Missing oscillator");
    };
    oscillator.transpose = 7;
    let (crossings, _, _) = render(&prepare(&patch)?.request(Some(69), Wheels::default())?)?;
    assert!((658..=660).contains(&crossings));

    let note_cable = patch
        .graph
        .cables
        .iter()
        .position(|link| patch.node(link.source.node).kind() == ModuleKind::NoteToPitch)
        .ok_or("Missing note route")?;
    patch.remove(EditTarget::Cable(note_cable));
    let (crossings, _, _) = render(&prepare(&patch)?.request(Some(60), Wheels::default())?)?;
    assert!((658..=660).contains(&crossings));
    Ok(())
}

#[test]
fn audio_and_pitch_follow_the_authored_connections() -> Result<(), &'static str> {
    let mut patch = examples::starter();
    let note_cable = patch
        .graph
        .cables
        .iter()
        .position(|link| patch.node(link.source.node).kind() == ModuleKind::NoteToPitch)
        .ok_or("Missing note route")?;
    patch.remove(EditTarget::Cable(note_cable));
    let voice = prepare(&patch)?;
    let (crossings, _, _) = render(&voice.request(Some(60), Wheels::default())?)?;
    assert!((439..=441).contains(&crossings));

    let filter = patch
        .nodes()
        .position(|node| node.kind() == ModuleKind::Filter)
        .ok_or("Missing filter")?;
    patch.remove(EditTarget::Node(filter));
    assert_eq!(prepare(&patch).err(), Some("Connect audio to Level / pan."));
    assert!(prepare(&super::super::sound_lab::example()).is_err());
    Ok(())
}

#[test]
fn pro_800_round_trips_and_renders_chords_with_poly_mod() -> anyhow::Result<()> {
    use super::super::instrument_file;
    let diagram = examples::pro_800();
    assert_eq!(diagram.graph.voices.get(), 8);
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("pro-800.madinstrument");
    instrument_file::save(&diagram, &path)?;
    let mut restored = instrument_file::load(&path)?;
    assert!(restored.graph == diagram.graph);

    let chord = [48, 55, 60, 64];
    let mut original = start_keyboard(&restored, &chord).map_err(anyhow::Error::msg)?;
    let mut single = start_keyboard(&restored, &[48]).map_err(anyhow::Error::msg)?;
    let switch = restored
        .nodes()
        .position(|node| node.title == "Poly-Mod")
        .ok_or_else(|| anyhow::anyhow!("Missing Poly-Mod switch"))?;
    restored.graph.modules[switch] = ModuleSettings::RoutingSwitch([true, true, false]);
    let mut modulated = start_keyboard(&restored, &chord).map_err(anyhow::Error::msg)?;
    let (mut peak, mut chord_difference, mut modulation_difference) = (0.0_f64, 0.0_f64, 0.0_f64);
    for _ in 0..12_000 {
        let [left, right] = original.next_frame();
        let sample = modulated.next_frame()[0];
        assert!(left.is_finite() && sample.is_finite());
        assert_eq!(left.to_bits(), right.to_bits());
        peak = peak.max(left.abs());
        chord_difference = chord_difference.max((left - single.next_frame()[0]).abs());
        modulation_difference = modulation_difference.max((left - sample).abs());
    }
    assert!(peak > 0.05 && peak < 0.98);
    assert!(chord_difference > 0.03 && modulation_difference > 0.01);
    Ok(())
}

#[test]
fn the_pro_800_lfo_routes_can_each_be_switched_during_a_held_note() -> Result<(), &'static str> {
    let mut patch = examples::pro_800();
    let switch = patch
        .nodes()
        .position(|node| node.kind() == ModuleKind::RoutingSwitch)
        .ok_or("Missing LFO routing switch")?;
    let request = |patch: &super::Diagram| prepare(patch)?.request(Some(60), Wheels::default());
    patch.graph.modules[switch] = ModuleSettings::RoutingSwitch([false; 3]);
    let all_off = request(&patch)?;

    for port in 0..3 {
        let (mut dry, _) = start_voice(&all_off)?;
        let (mut switched, dry_control) = start_voice(&all_off)?;
        for _ in 0..6_000 {
            assert_eq!(
                dry.next_sample().to_bits(),
                switched.next_sample().to_bits()
            );
        }

        let mut enabled = [false; 3];
        enabled[port] = true;
        patch.graph.modules[switch] = ModuleSettings::RoutingSwitch(enabled);
        let wet_control = prepare_control(&request(&patch)?, SampleRate::new(48_000)?)?;
        switched.apply(&wet_control);

        // The first frame is still the held note and the route ramps in over a few milliseconds.
        assert!((dry.next_sample() - switched.next_sample()).abs() < 0.002);
        let difference = (0..24_000)
            .map(|_| (dry.next_sample() - switched.next_sample()).abs())
            .fold(0.0, f64::max);
        assert!(
            difference > 0.015,
            "Output {port} changed the sound by only {difference}"
        );

        switched.apply(&dry_control);
        let peak = (0..6_000)
            .map(|_| switched.next_sample().abs())
            .fold(0.0, f64::max);
        assert!(peak > 0.03);
    }
    Ok(())
}

#[test]
fn chained_routing_switches_validate_connections_even_with_muted_outputs()
-> Result<(), &'static str> {
    use eframe::egui::pos2;

    let mut patch = examples::pro_800();
    let switch = patch
        .nodes()
        .position(|node| node.kind() == ModuleKind::RoutingSwitch)
        .ok_or("Missing LFO routing switch")?;
    let lfo = patch
        .nodes()
        .position(|node| node.kind() == ModuleKind::Lfo)
        .ok_or("Missing LFO")?;
    let upstream = patch.add_module(ModuleKind::RoutingSwitch, pos2(0.0, 0.0));
    examples::route(&mut patch, (lfo, 0), (upstream, 0), None);
    examples::route(&mut patch, (upstream, 1), (switch, 0), None);
    assert!(prepare(&patch).is_ok());

    examples::route(&mut patch, (switch, 2), (upstream, 0), None);
    assert_eq!(
        prepare(&patch).err(),
        Some("Instrument connections form a cycle")
    );
    Ok(())
}

#[test]
fn each_poly_mod_destination_can_switch_both_live_sources() -> Result<(), &'static str> {
    use crate::application::audition::OSCILLATOR_MOD_OUTPUT;
    let mut patch = examples::pro_800();
    let switch = patch
        .nodes()
        .position(|node| node.title == "Poly-Mod")
        .ok_or("Missing Poly-Mod switch")?;
    let mixer = patch
        .nodes()
        .position(|node| node.kind() == ModuleKind::ControlMixer)
        .ok_or("Missing source mixer")?;
    let request = |value: &super::Diagram| prepare(value)?.request(Some(60), Wheels::default());
    let all_off = request(&patch)?;
    let mut disconnected = patch.clone();
    disconnected.remove(EditTarget::Node(switch));
    let bypass = request(&disconnected)?;

    let (mut disabled, _) = start_voice(&all_off)?;
    let (mut bypassed, _) = start_voice(&bypass)?;
    for _ in 0..6_000 {
        assert_eq!(
            disabled.next_sample().to_bits(),
            bypassed.next_sample().to_bits()
        );
    }

    for output in 0..2 {
        let mut open = [false; 3];
        open[output] = true;
        patch.graph.modules[switch] = ModuleSettings::RoutingSwitch(open);
        for only_oscillator in [false, true] {
            let mut isolated = patch.clone();
            for cable in &mut isolated.graph.cables {
                if cable.target.node == mixer
                    && (cable.source.port == OSCILLATOR_MOD_OUTPUT) != only_oscillator
                    && let Some(amount) = &mut cable.amount
                {
                    amount.value = 0.0;
                }
            }
            let rate = SampleRate::new(48_000)?;
            let wet = prepare_control(&request(&isolated)?, rate)?;
            let (mut dry, _) = start_voice(&all_off)?;
            let (mut switched, _) = start_voice(&all_off)?;
            for _ in 0..6_000 {
                dry.next_sample();
                switched.next_sample();
            }
            switched.apply(&wet);
            assert!((dry.next_sample() - switched.next_sample()).abs() < 0.003);
            let difference = (0..6_000)
                .map(|_| (dry.next_sample() - switched.next_sample()).abs())
                .fold(0.0, f64::max);
            assert!(
                difference > 0.012,
                "Output {output}, oscillator-only {only_oscillator}: {difference}"
            );
        }
    }
    Ok(())
}

#[test]
fn syncussion_pads_ring_independently_and_finish_their_one_shot_while_held() -> anyhow::Result<()> {
    use super::super::instrument_file;
    let mut patch = examples::syncussion();
    patch.graph.voices = crate::playback::VoiceCount::new(1).map_err(anyhow::Error::msg)?;
    patch.graph.keyboard.unison = true;
    let mut outputs = patch
        .graph
        .modules
        .iter_mut()
        .filter_map(|module| match module {
            ModuleSettings::LevelPan { pan, .. } => Some(pan),
            _ => None,
        });
    *outputs
        .next()
        .ok_or_else(|| anyhow::anyhow!("Missing channel one"))? = 0.0;
    *outputs
        .next()
        .ok_or_else(|| anyhow::anyhow!("Missing channel two"))? = 1.0;
    let directory = tempfile::tempdir()?;
    let destination = directory.path().join("drums.madinstrument");
    instrument_file::save(&patch, &destination)?;
    let restored = instrument_file::load(&destination)?;
    assert!(restored.graph == patch.graph);

    for (played, expected) in [
        (&[36][..], [true, false]),
        (&[38][..], [false, true]),
        (&[36, 38][..], [true, true]),
        (&[48][..], [false, false]),
    ] {
        let mut player = start_keyboard(&restored, played).map_err(anyhow::Error::msg)?;
        let mut peaks = [0.0_f64; 2];
        for _ in 0..4800 {
            for (peak, sample) in peaks.iter_mut().zip(player.next_frame()) {
                *peak = peak.max(sample.abs());
            }
        }
        for (peak, sounds) in peaks.into_iter().zip(expected) {
            if sounds {
                assert!((0.02..0.7).contains(&peak), "{played:?}: {peak}");
            } else {
                assert!(peak.abs() < 1e-12, "{played:?}: {peak}");
            }
        }
        for _ in 0..12_000 {
            player.next_frame();
        }
        assert!(
            player
                .next_frame()
                .into_iter()
                .all(|sample| sample.abs() < 1e-12)
        );
    }
    Ok(())
}

#[test]
fn a_new_pad_strike_restarts_even_if_another_input_still_holds_the_note() -> Result<(), &'static str>
{
    use crate::{
        generator::Note,
        playback::{Edge, TimedNote},
    };
    let patch = examples::syncussion();
    let mut player = start_keyboard(&patch, &[36])?;
    for _ in 0..12_000 {
        player.next_frame();
    }
    assert!(player.next_frame()[0].abs() < 1e-12);
    player.note(TimedNote::new(player.frame(), Edge::press(Note::new(36)?)))?;
    let peak = (0..4800)
        .map(|_| player.next_frame()[0].abs())
        .fold(0.0, f64::max);
    assert!(peak > 0.05);
    Ok(())
}

#[test]
fn retriggering_a_sine_kick_preserves_the_waveform_while_the_tail_is_audible()
-> Result<(), &'static str> {
    use crate::{
        filter::Response,
        generator::Note,
        percussion::Direction,
        playback::{Edge, TimedNote},
    };

    let mut patch = examples::syncussion();
    for module in &mut patch.graph.modules {
        match module {
            ModuleSettings::Percussion(source) => source.direction = Direction::Off,
            ModuleSettings::Filter(filter) => {
                filter.cutoff = 1.0;
                filter.response = Response::ResonantLowPass24;
            }
            _ => {}
        }
    }
    let note = Note::new(36)?;
    let mut player = start_keyboard(&patch, &[note.number()])?;
    let mut last = 0.0_f64;
    let mut fresh_delta = 0.0_f64;
    for _ in 0..218 {
        let sample = player.next_frame()[0];
        fresh_delta = fresh_delta.max((sample - last).abs());
        last = sample;
    }
    assert!(last > 0.1);
    player.note(TimedNote::new(player.frame(), Edge::Off(note)))?;
    player.note(TimedNote::new(player.frame(), Edge::press(note)))?;
    let mut retrigger_delta = 0.0_f64;
    for _ in 0..24 {
        let sample = player.next_frame()[0];
        retrigger_delta = retrigger_delta.max((sample - last).abs());
        last = sample;
    }

    assert!(
        retrigger_delta < 2.0 * fresh_delta,
        "Max single-sample jump at retrigger {retrigger_delta:.5}, fresh kick {fresh_delta:.5}"
    );
    Ok(())
}

#[test]
fn kick_release_and_overlap_do_not_add_a_sharp_edge() -> Result<(), &'static str> {
    use crate::{
        envelope::Curve,
        generator::Note,
        instrument::EnvelopeParameters,
        playback::{Edge, TimedNote},
    };

    let note = Note::new(36)?;
    for (one_shot, release_ms, curve, edge_limit) in [
        (false, 1.0, Curve::Linear, 0.001),
        (false, 1.0, Curve::Exponential, 0.003),
        (false, 44.0, Curve::Linear, 0.000_030),
        (false, 44.0, Curve::Exponential, 0.000_080),
        (true, 44.0, Curve::Linear, 0.000_550),
    ] {
        let mut patch = examples::syncussion();
        for (view, settings) in patch.node_views.iter().zip(&mut patch.graph.modules) {
            match settings {
                ModuleSettings::Envelope(envelope) if view.title == "Decay 1" => {
                    *envelope = EnvelopeParameters {
                        curve,
                        one_shot,
                        ..EnvelopeParameters::from_times(1.0, 330.0, 0.0, release_ms)
                    };
                }
                ModuleSettings::Percussion(source) if view.title == "Percussion source 1" => {
                    source.sweep_time = (11.0_f32 / 3.0).ln() / 160.0_f32.ln();
                }
                _ => {}
            }
        }
        // Fire or release at different phases of the sweep and decay.
        for onset in [
            48, 65, 90, 130, 178, 216, 260, 450, 700, 1130, 2400, 4800, 7500,
        ] {
            let mut uninterrupted = start_keyboard(&patch, &[36])?;
            let mut player = start_keyboard(&patch, &[36])?;
            for _ in 0..onset {
                uninterrupted.next_frame();
                player.next_frame();
            }
            player.note(TimedNote::new(player.frame(), Edge::Off(note)))?;
            if one_shot {
                player.note(TimedNote::new(player.frame(), Edge::press(note)))?;
            }

            // Remove the ongoing kick so the result measures the new edge alone.
            let mut previous = 0.0_f64;
            let mut previous_delta = 0.0_f64;
            for _ in 0..48 {
                let difference = player.next_frame()[0] - uninterrupted.next_frame()[0];
                let delta = difference - previous;
                let edge = (delta - previous_delta).abs();
                assert!(
                    edge < edge_limit,
                    "Edge {edge:.6} at frame {onset}, one-shot {one_shot}, {curve:?} {release_ms} ms"
                );
                previous_delta = delta;
                previous = difference;
            }
            if !one_shot && release_ms < 2.0 {
                for _ in 0..240 {
                    player.next_frame();
                }
                assert!(player.next_frame()[0].abs() < 1e-12);
            }
        }
    }
    Ok(())
}
