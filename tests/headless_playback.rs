//! Integration tests of instrument loading, routing, and offline sound.

use anyhow::{Context, Result};
use serde_json::{Value, json};
use tonwerft::{Instrument, InstrumentPlayer};

const STARTER: &[u8] = include_bytes!("fixtures/starter.twi");
const XM_STACK: &[u8] = include_bytes!("fixtures/xm-stack.twi");
const BASS_KICK: &[u8] = include_bytes!("fixtures/bass-kick.twi");
const SAMPLE_RATE: u32 = 48_000;
const CHORD: [u8; 3] = [48, 55, 60];

fn assert_baseline(player: &mut InstrumentPlayer<'_>, samples: &str) -> Result<()> {
    // Stereo samples captured at fixed frame offsets after verifying gain smoothing.
    // Allow small platform differences in floating-point waveform math.
    let expected: Vec<(usize, [f64; 2])> = serde_json::from_str(samples)?;
    let mut frame = 0;
    for (offset, reference) in expected {
        for _ in frame..offset {
            player.render_frame();
        }
        let actual = player.render_frame();
        for (channel, (actual, reference)) in actual.into_iter().zip(reference).enumerate() {
            assert!(
                (actual - reference).abs() < 1e-8,
                "Frame {offset}, channel {channel}: expected {reference}, got {actual}"
            );
        }
        frame = offset + 1;
    }
    Ok(())
}

#[test]
fn modulation_and_stack_match_the_audio_reference() -> Result<()> {
    for (definition, samples, bend, wheel) in [
        (
            STARTER,
            include_str!("fixtures/starter-audio.json"),
            0.3,
            0.65,
        ),
        (
            XM_STACK,
            include_str!("fixtures/xm-stack-audio.json"),
            0.25,
            0.4,
        ),
    ] {
        let instrument = Instrument::from_json(definition)?;
        let mut player = instrument.prepare(SAMPLE_RATE)?;
        player.play_notes(&CHORD, bend, wheel)?;
        assert_baseline(&mut player, samples)?;
    }
    Ok(())
}

#[test]
fn sequenced_bass_and_kick_keep_their_audio_and_transport() -> Result<()> {
    let instrument = Instrument::from_json(BASS_KICK)?;
    let mut player = instrument.prepare(SAMPLE_RATE)?;
    player.set_sequence_playing(true)?;
    assert_baseline(&mut player, include_str!("fixtures/bass-kick-audio.json"))?;
    assert!(player.sequence_step().is_some());
    player.stop()?;
    assert!(player.sequence_step().is_none());
    assert!(
        player
            .render_frame()
            .iter()
            .all(|sample| sample.abs() < f64::EPSILON)
    );
    Ok(())
}

#[test]
fn renaming_and_rearranging_the_faceplate_has_no_audible_effect() -> Result<()> {
    let mut edited: Value = serde_json::from_slice(XM_STACK)?;
    let modules = edited["modules"]
        .as_array_mut()
        .context("Missing fixture modules")?;
    let mut controls = Vec::new();
    for (index, module) in (0_u16..).zip(modules) {
        module["title"] = serde_json::json!(format!("Module {index}"));
        module["position"] = serde_json::json!([f32::from(index) * -40.0, f32::from(index) * 80.0]);
        if matches!(
            module["preview"]["type"].as_str(),
            Some(
                "envelope"
                    | "lfo"
                    | "oscillator"
                    | "filter"
                    | "mono_mixer"
                    | "note_to_pitch"
                    | "level_pan"
            )
        ) {
            controls.push(index);
        }
    }
    controls.reverse();
    edited["panel"] = serde_json::json!({"sections": [
        {"title": "Reordered controls", "modules": controls}
    ]});
    let instrument = Instrument::from_json(XM_STACK)?;
    let relaid = Instrument::from_json(&serde_json::to_vec(&edited)?)?;
    let mut before = instrument.prepare(SAMPLE_RATE)?;
    let mut after = relaid.prepare(SAMPLE_RATE)?;
    before.play_notes(&CHORD, 0.25, 0.4)?;
    after.play_notes(&CHORD, 0.25, 0.4)?;
    for _ in 0..12_000 {
        assert_eq!(
            before.render_frame().map(f64::to_bits),
            after.render_frame().map(f64::to_bits)
        );
    }
    Ok(())
}

#[test]
fn headless_loading_rejects_an_invalid_route_and_preparation_rejects_an_incomplete_one()
-> Result<()> {
    let mut document: Value = serde_json::from_slice(STARTER)?;
    let routes = document["cables"]
        .as_array_mut()
        .context("Missing fixture cables")?;
    routes.retain(|route| route["target"]["node"] != 6);
    let instrument = Instrument::from_json(&serde_json::to_vec(&document)?)?;
    assert!(instrument.prepare(SAMPLE_RATE).is_err());

    document["cables"][0]["source"]["port"] = serde_json::json!(999);
    let error = Instrument::from_json(&serde_json::to_vec(&document)?)
        .err()
        .context("Invalid source port was accepted")?;
    assert!(format!("{error:#}").contains("Source port is missing"));
    Ok(())
}

#[test]
fn discrete_notes_render_with_exact_onset_and_release() -> Result<()> {
    let instrument = Instrument::from_json(STARTER)?;
    let mut player = instrument.prepare(SAMPLE_RATE)?;
    for _ in 0..256 {
        assert!(
            player
                .render_frame()
                .iter()
                .all(|sample| sample.abs() < f64::EPSILON)
        );
    }
    player.note_on(69)?;
    let peak = (0..2400)
        .flat_map(|_| player.render_frame())
        .map(f64::abs)
        .fold(0.0, f64::max);
    assert!(peak > 0.01);
    player.note_off(69)?;
    for _ in 0..30_000 {
        player.render_frame();
    }
    assert!(
        player
            .render_frame()
            .iter()
            .all(|sample| sample.abs() < f64::EPSILON)
    );
    Ok(())
}

#[test]
fn fast_sine_attack_and_release_have_no_sharp_gain_edges() -> Result<()> {
    let mut patch: Value = serde_json::from_slice(STARTER)?;
    patch["voices"] = json!(1);
    let oscillator = &mut patch["modules"][2]["preview"]["settings"];
    oscillator["shape"] = json!("sine");
    oscillator["phase"] = json!(0.25);

    let envelope = &mut patch["modules"][7]["preview"]["settings"];
    envelope["attack"] = json!(0.0); // 1 ms
    envelope["release"] = json!(0.0); // 1 ms

    // Route the oscillator straight to the level module to isolate its gain contour.
    let routes = patch["cables"]
        .as_array_mut()
        .context("Missing fixture cables")?;
    routes[2]["target"]["node"] = json!(5);
    routes.remove(3);
    let instrument = Instrument::from_json(&serde_json::to_vec(&patch)?)?;

    for rate in [32_000, 48_000, 96_000, 384_000] {
        let mut player = instrument.prepare(rate)?;
        let edge_limit = 0.000_32 * (48_000.0 / f64::from(rate)).powi(2);
        let mut previous = 0.0;
        let mut previous_delta = 0.0;
        let mut peak = 0.0_f64;
        let mut edge = 0.0_f64;
        player.note_on(33)?; // 55 Hz with the waveform starting near its peak.
        for _ in 0..rate / 50 {
            let sample = player.render_frame()[0];
            let delta = sample - previous;
            peak = peak.max(sample.abs());
            edge = edge.max((delta - previous_delta).abs());
            previous_delta = delta;
            previous = sample;
        }
        assert!(edge < edge_limit, "Attack edge {edge:.7} at {rate} Hz");
        assert!(
            (0.24..0.26).contains(&peak),
            "Attack peak {peak:.7} at {rate} Hz"
        );

        player.note_off(33)?;
        edge = 0.0;
        for _ in 0..rate * 6 / 1000 {
            let sample = player.render_frame()[0];
            let delta = sample - previous;
            edge = edge.max((delta - previous_delta).abs());
            previous_delta = delta;
            previous = sample;
        }
        assert!(edge < edge_limit, "Release edge {edge:.7} at {rate} Hz");
        assert!(player.render_frame()[0].abs() < f64::EPSILON);
    }
    Ok(())
}

fn effect_chain(effects: &[(&str, [f32; 4])]) -> Result<Vec<u8>> {
    let mut document: Value = serde_json::from_slice(STARTER)?;
    let modules = document["modules"]
        .as_array_mut()
        .context("Missing modules")?;
    let master = modules
        .iter()
        .position(|node| node["preview"]["type"] == "master")
        .context("Missing master output")?;
    let first = modules.len();
    for &(kind, knobs) in effects {
        modules.push(json!({
            "title": kind,
            "position": [0, 0],
            "preview": { "type": "stereo_effect", "settings": { "kind": kind, "knobs": knobs } }
        }));
    }
    let routes = document["cables"]
        .as_array_mut()
        .context("Missing cables")?;
    let output = routes
        .iter_mut()
        .find(|route| route["target"]["node"] == master)
        .context("Missing stereo output connection")?;
    output["target"]["node"] = first.into();
    for (index, _) in effects.iter().enumerate() {
        let node = first + index;
        routes.push(json!({
            "source": {"node": node, "port": 0},
            "target": {
                "node": if index + 1 == effects.len() { master } else { node + 1 },
                "port": 0
            },
            "description": "",
            "amount": null
        }));
    }
    Ok(serde_json::to_vec(&document)?)
}

#[test]
fn a_wet_stereo_delay_repeats_the_instrument_output_at_its_authored_time() -> Result<()> {
    let original = Instrument::from_json(STARTER)?;
    let effected = Instrument::from_json(&effect_chain(&[("delay", [0.0, 0.0, 0.0, 1.0])])?)?;
    let mut dry = original.prepare(SAMPLE_RATE)?;
    let mut wet = effected.prepare(SAMPLE_RATE)?;
    dry.play_notes(&CHORD, 0.0, 0.0)?;
    wet.play_notes(&CHORD, 0.0, 0.0)?;
    let source: Vec<_> = (0..2_000).map(|_| dry.render_frame()).collect();
    assert!(source.iter().any(|frame| frame[0].abs() > 0.01));

    for i in 0_usize..2_000 {
        let expected = i
            .checked_sub(480)
            .map_or([0.0; 2], |position| source[position]);
        for (sample, target) in wet.render_frame().into_iter().zip(expected) {
            assert!(
                (sample - target).abs() < 1.0e-11,
                "Unexpected delay sample at frame {i}"
            );
        }
    }
    wet.stop()?;
    for _ in 0..960 {
        assert!(
            wet.render_frame()
                .iter()
                .all(|sample| sample.abs() < f64::EPSILON)
        );
    }
    Ok(())
}

#[test]
fn a_reverb_in_series_with_delay_creates_a_stereo_tail() -> Result<()> {
    let bytes = effect_chain(&[
        ("delay", [0.0, 0.0, 0.0, 1.0]),
        ("reverb", [0.24, 0.0, 0.45, 1.0]),
    ])?;
    let instrument = Instrument::from_json(&bytes)?;
    let mut player = instrument.prepare(SAMPLE_RATE)?;
    player.note_on(60)?;
    for _ in 0..480 {
        assert!(
            player
                .render_frame()
                .iter()
                .all(|sample| sample.abs() < f64::EPSILON)
        );
    }
    player.note_off(60)?;
    let mut energy = 0.0;
    let mut stereo_difference = 0.0;
    for _ in 0..24_000 {
        let [left, right] = player.render_frame();
        assert!(left.is_finite() && right.is_finite());
        energy += left.abs() + right.abs();
        stereo_difference += (left - right).abs();
    }
    assert!(energy > 1.0);
    assert!(stereo_difference > 0.1);
    assert!(Instrument::from_json(&effect_chain(&[("reverb", [0.0, 0.0, 2.0, 0.0])])?).is_err());
    Ok(())
}

#[test]
fn a_saved_chorus_spreads_and_modulates_the_instrument_output() -> Result<()> {
    let centered = Instrument::from_json(&effect_chain(&[("chorus", [0.6, 0.75, 0.0, 1.0])])?)?;
    let spread = Instrument::from_json(&effect_chain(&[("chorus", [0.6, 0.75, 1.0, 1.0])])?)?;
    let fixed = Instrument::from_json(&effect_chain(&[("chorus", [0.6, 0.0, 0.0, 1.0])])?)?;
    let mut centered = centered.prepare(SAMPLE_RATE)?;
    let mut spread = spread.prepare(SAMPLE_RATE)?;
    let mut fixed = fixed.prepare(SAMPLE_RATE)?;
    for player in [&mut centered, &mut spread, &mut fixed] {
        player.note_on(60)?;
    }
    let mut energy = 0.0;
    let mut stereo_difference = 0.0;
    let mut modulation_difference = 0.0;
    for _ in 0..8_000 {
        let [left, right] = centered.render_frame();
        assert!((left - right).abs() < 1.0e-11);
        let [wide_left, wide_right] = spread.render_frame();
        assert!((wide_left - left).abs() < 1.0e-11);
        stereo_difference += (wide_left - wide_right).abs();
        modulation_difference += (left - fixed.render_frame()[0]).abs();
        energy += wide_left.abs() + wide_right.abs();
    }
    assert!(energy > 1.0);
    assert!(stereo_difference > 1.0);
    assert!(modulation_difference > 1.0);
    Ok(())
}

#[test]
fn a_saved_instrument_compressor_controls_peaks_and_unity_ratio_passes_audio() -> Result<()> {
    let dry = Instrument::from_json(STARTER)?;
    let compressed =
        Instrument::from_json(&effect_chain(&[("compressor", [0.0, 1.0, 0.0, 0.0])])?)?;
    let unity = Instrument::from_json(&effect_chain(&[("compressor", [0.0, 0.0, 0.0, 0.0])])?)?;
    let mut dry = dry.prepare(SAMPLE_RATE)?;
    let mut compressed = compressed.prepare(SAMPLE_RATE)?;
    let mut unity = unity.prepare(SAMPLE_RATE)?;
    for player in [&mut dry, &mut compressed, &mut unity] {
        player.note_on(48)?;
    }
    let mut dry_peak = 0.0_f64;
    let mut limited_peak = 0.0_f64;
    for _ in 0..8_000 {
        let reference = dry.render_frame();
        assert_eq!(
            unity.render_frame().map(f64::to_bits),
            reference.map(f64::to_bits)
        );
        let output = compressed.render_frame();
        for (wet, dry) in output.into_iter().zip(reference) {
            assert!(wet.abs() <= dry.abs() + 1.0e-11);
        }
        dry_peak = dry_peak.max(reference[0].abs());
        limited_peak = limited_peak.max(output[0].abs());
    }
    assert!(dry_peak > 0.01 && limited_peak > 0.0);
    assert!(limited_peak < dry_peak * 0.5);
    Ok(())
}
