//! Built-in patches for the routing canvas.

use super::model::{Diagram, Endpoint, ModuleKind, ModuleSettings, Selection, SocketId};
use crate::{
    application::audition::{
        OSCILLATOR_CYCLE_OUTPUT, OSCILLATOR_PITCH_OFFSET_INPUT, OSCILLATOR_SYNC_INPUT,
    },
    oscillator::Waveform,
    sequencer::{NoteStep, Pattern},
};
use eframe::egui::pos2;

mod pro_800;
pub(super) use pro_800::pro_800;
mod syncussion;
pub(super) use syncussion::syncussion;

struct BassVoice {
    tuning: usize,
    oscillator: usize,
    filter: usize,
    lfo: usize,
    envelope: usize,
    level: usize,
    master: usize,
}

pub(super) fn starter() -> Diagram {
    bass_voice().0
}

fn bass_voice() -> (Diagram, BassVoice) {
    use ModuleKind::{Envelope, Filter, Keyboard, LevelPan, Lfo, Master, NoteToPitch, Oscillator};
    let mut diagram = Diagram::default();
    let keyboard = diagram.add_module(Keyboard, pos2(0.0, 320.0));
    let tuning = diagram.add_module(NoteToPitch, pos2(440.0, 190.0));
    let oscillator = diagram.add_module(Oscillator, pos2(760.0, 20.0));
    let lfo = diagram.add_module(Lfo, pos2(1368.0, -60.0));
    let filter = diagram.add_module(Filter, pos2(1810.0, 360.0));
    let level = diagram.add_module(LevelPan, pos2(2130.0, 425.0));
    let output = diagram.add_module(Master, pos2(2450.0, 425.0));
    let envelope = diagram.add_module(Envelope, pos2(410.0, 605.0));

    if let ModuleSettings::Oscillator(preview) = &mut diagram.graph.modules[oscillator] {
        preview.shape = Waveform::Saw;
    }

    diagram.graph.modules[lfo] =
        ModuleSettings::Lfo(crate::instrument::LfoParameters::with_rate(0.8));

    for (source, target) in [
        ((keyboard, 0), (tuning, 0)),
        ((tuning, 0), (oscillator, 0)),
        ((oscillator, 0), (filter, 0)),
        ((filter, 0), (level, 0)),
        ((level, 0), (output, 0)),
        ((keyboard, 1), (envelope, 0)),
        ((envelope, 0), (level, 1)),
    ] {
        route(&mut diagram, source, target, None);
    }
    route(&mut diagram, (keyboard, 2), (oscillator, 2), Some(2.0));
    route(&mut diagram, (keyboard, 3), (filter, 1), Some(2.0));
    route(&mut diagram, (lfo, 0), (filter, 1), Some(1.0));
    diagram.selected = None;
    (
        diagram,
        BassVoice {
            tuning,
            oscillator,
            filter,
            lfo,
            envelope,
            level,
            master: output,
        },
    )
}

pub(super) fn xm_voice() -> Diagram {
    let mut diagram = Diagram::default();
    let keyboard = diagram.add_module(ModuleKind::Keyboard, pos2(0.0, 320.0));
    let level = add_xm_layer(&mut diagram, keyboard, 0.0, "", XmTone::Sweep);
    let master = diagram.add_module(ModuleKind::Master, pos2(3150.0, 744.0));
    route(&mut diagram, (level, 0), (master, 0), None);
    diagram.selected = None;
    diagram
}

pub(super) fn xm_stack() -> Diagram {
    let mut diagram = Diagram::default();
    diagram.appearance.finish = Some(crate::instrument::document::Finish::FlightDeck);
    let keyboard = diagram.add_module(ModuleKind::Keyboard, pos2(0.0, 1010.0));
    let layer_one = add_xm_layer(&mut diagram, keyboard, 0.0, "XM 1 · ", XmTone::Sweep);
    let layer_two = add_xm_layer(&mut diagram, keyboard, 1250.0, "XM 2 · ", XmTone::Warm);
    diagram.graph.modules[layer_one] = ModuleSettings::LevelPan {
        level: 0.94,
        pan: 0.28,
    };
    diagram.graph.modules[layer_two] = ModuleSettings::LevelPan {
        level: 0.90,
        pan: 0.72,
    };
    let mixer = diagram.add_module(ModuleKind::Mixer, pos2(3220.0, 1300.0));
    let master = diagram.add_module(ModuleKind::Master, pos2(3520.0, 1300.0));
    route(&mut diagram, (layer_one, 0), (mixer, 0), None);
    route(&mut diagram, (layer_two, 0), (mixer, 1), None);
    route(&mut diagram, (mixer, 0), (master, 0), None);
    diagram.selected = None;
    diagram
}

#[derive(Clone, Copy)]
enum XmTone {
    Sweep,
    Warm,
}

fn add_xm_layer(
    diagram: &mut Diagram,
    keyboard: usize,
    top: f32,
    prefix: &str,
    tone: XmTone,
) -> usize {
    use crate::instrument::{EnvelopeParameters, LfoParameters};
    use ModuleKind::{Envelope, Filter, LevelPan, Lfo, MonoMixer, Noise, NoteToPitch, Oscillator};

    let mut module = |kind, x, y, title| {
        let index = diagram.add_module(kind, pos2(x, top + y));
        diagram.node_views[index].title = format!("{prefix}{title}");
        index
    };
    let tuning = module(NoteToPitch, 440.0, 190.0, "Note to pitch");
    let saw = module(Oscillator, 760.0, 20.0, "Saw oscillator");
    let lfo = module(Lfo, 1368.0, -60.0, "LFO");
    let filter = module(Filter, 2500.0, 725.0, "Filter");
    let level = module(LevelPan, 2870.0, 744.0, "Level / pan");
    let amplitude = module(Envelope, 410.0, 605.0, "Amplitude envelope");
    let pitch = module(Envelope, 930.0, 640.0, "Pitch envelope");
    let pulse = module(Oscillator, 1450.0, 586.0, "Pulse oscillator");
    let noise = module(Noise, 2080.0, 405.0, "Noise");
    let mixer = module(MonoMixer, 2110.0, 700.0, "Mono mixer");

    let sweep = matches!(tone, XmTone::Sweep);
    if let ModuleSettings::Oscillator(oscillator) = &mut diagram.graph.modules[saw] {
        oscillator.shape = Waveform::SawPulse;
        oscillator.pulse_mix = if sweep { 0.15 } else { 0.35 };
    }
    if let ModuleSettings::Oscillator(oscillator) = &mut diagram.graph.modules[pulse] {
        oscillator.shape = Waveform::SawPulse;
        oscillator.pulse_mix = 0.9;
        oscillator.detune = if sweep { 7.0 } else { -12.0 };
        oscillator.transpose = if sweep { 7 } else { 0 };
        oscillator.sync_enabled = sweep;
    }
    if !sweep {
        diagram.graph.modules[amplitude] =
            ModuleSettings::Envelope(EnvelopeParameters::from_times(45.0, 200.0, 0.65, 550.0));
        if let ModuleSettings::Filter(settings) = &mut diagram.graph.modules[filter] {
            settings.cutoff = 0.49;
        }
    }
    diagram.graph.modules[tuning] =
        ModuleSettings::NoteToPitch(crate::instrument::TuningParameters {
            glide_ms: 80.0,
            cents: 0.0,
        });
    diagram.graph.modules[lfo] =
        ModuleSettings::Lfo(LfoParameters::with_rate(if sweep { 0.8 } else { 0.35 }));
    diagram.graph.modules[pitch] =
        ModuleSettings::Envelope(EnvelopeParameters::from_times(12.0, 450.0, 0.0, 180.0));
    diagram.graph.modules[mixer] = ModuleSettings::MonoMixer([0.75, 0.45, 0.0]);

    for (source, target) in [
        ((keyboard, 0), (tuning, 0)),
        ((tuning, 0), (saw, 0)),
        ((tuning, 0), (pulse, 0)),
        ((keyboard, 1), (amplitude, 0)),
        ((keyboard, 1), (pitch, 0)),
        ((amplitude, 0), (level, 1)),
        ((saw, 0), (mixer, 0)),
        ((pulse, 0), (mixer, 1)),
        ((noise, 0), (mixer, 2)),
        ((mixer, 0), (filter, 0)),
        ((filter, 0), (level, 0)),
        (
            (saw, OSCILLATOR_CYCLE_OUTPUT),
            (pulse, OSCILLATOR_SYNC_INPUT),
        ),
    ] {
        route(diagram, source, target, None);
    }
    for (source, target, amount) in [
        ((keyboard, 2), (saw, OSCILLATOR_PITCH_OFFSET_INPUT), 2.0),
        ((keyboard, 2), (pulse, OSCILLATOR_PITCH_OFFSET_INPUT), 2.0),
        ((keyboard, 3), (filter, 1), 2.0),
        (
            (pitch, 0),
            (pulse, OSCILLATOR_PITCH_OFFSET_INPUT),
            if sweep { 24.0 } else { 2.0 },
        ),
        ((pitch, 0), (filter, 1), 0.75),
        ((lfo, 0), (pulse, 3), 30.0),
    ] {
        route(diagram, source, target, Some(amount));
    }
    level
}

pub(super) fn pulse_width() -> Diagram {
    let (mut diagram, voice) = bass_voice();
    diagram.node_views[voice.oscillator].title = "Pulse oscillator".into();
    if let ModuleSettings::Oscillator(oscillator) = &mut diagram.graph.modules[voice.oscillator] {
        oscillator.shape = Waveform::Pulse;
    }
    route_pulse_width(&mut diagram, &voice, voice.oscillator);
    diagram.selected = None;
    diagram
}

fn route_pulse_width(diagram: &mut Diagram, voice: &BassVoice, oscillator: usize) {
    if let Some(cable) = diagram.connection(
        Endpoint {
            node: voice.lfo,
            port: 0,
        },
        Endpoint {
            node: voice.filter,
            port: 1,
        },
    ) {
        diagram.remove(super::model::EditTarget::Cable(cable));
    }
    route(diagram, (voice.lfo, 0), (oscillator, 3), Some(30.0));
}

pub(super) fn sequencer() -> Diagram {
    let mut diagram = Diagram::default();
    let sequencer = diagram.add_module(ModuleKind::Sequencer, pos2(30.0, 90.0));
    diagram.graph.modules[sequencer] = ModuleSettings::Sequencer(jam_pattern());
    diagram.selected = None;
    diagram
}

fn jam_pattern() -> Pattern {
    Pattern {
        bpm: 120,
        bass: [
            (36, true),
            (36, false),
            (36, true),
            (39, true),
            (36, false),
            (36, true),
            (43, true),
            (36, false),
            (36, true),
            (36, false),
            (36, true),
            (46, true),
            (36, false),
            (43, true),
            (39, true),
            (36, false),
        ]
        .map(|(note, enabled)| NoteStep { note, enabled }),
        kick: [
            true, false, false, false, true, false, false, false, true, false, false, false, true,
            false, false, false,
        ],
    }
}

pub(super) fn jam() -> Diagram {
    use ModuleKind::{Envelope, LevelPan, Mixer, Oscillator, PitchSweep, Sequencer};
    let (mut diagram, bass) = bass_voice();
    diagram.node_views[bass.master].position = pos2(2810.0, 700.0);

    let sequencer = diagram.add_module(Sequencer, pos2(0.0, 0.0));
    let sweep = diagram.add_module(PitchSweep, pos2(430.0, 1160.0));
    let kick_osc = diagram.add_module(Oscillator, pos2(760.0, 1100.0));
    let kick_env = diagram.add_module(Envelope, pos2(1400.0, 1100.0));
    let kick_level = diagram.add_module(LevelPan, pos2(2110.0, 1280.0));
    let mixer = diagram.add_module(Mixer, pos2(2450.0, 700.0));
    for (index, name) in [
        (kick_osc, "Kick oscillator"),
        (kick_env, "Kick envelope"),
        (kick_level, "Kick level"),
    ] {
        diagram.node_views[index].title = name.into();
    }
    diagram.graph.modules[sequencer] = ModuleSettings::Sequencer(jam_pattern());
    if let ModuleSettings::Envelope(value) = &mut diagram.graph.modules[kick_env] {
        *value = crate::instrument::EnvelopeParameters::from_times(1.0, 125.0, 0.0, 36.0);
    }
    for (source, target) in [
        ((sequencer, 0), (bass.tuning, 0)),
        ((sequencer, 1), (bass.envelope, 0)),
        ((sequencer, 2), (sweep, 0)),
        ((sequencer, 2), (kick_env, 0)),
        ((sweep, 0), (kick_osc, 0)),
        ((kick_osc, 0), (kick_level, 0)),
        ((kick_env, 0), (kick_level, 1)),
        ((bass.level, 0), (mixer, 0)),
        ((kick_level, 0), (mixer, 1)),
        ((mixer, 0), (bass.master, 0)),
    ] {
        route(&mut diagram, source, target, None);
    }
    diagram.selected = None;
    diagram
}

pub(super) fn modulation_study() -> Diagram {
    use ModuleKind::{Envelope, Keyboard, Lfo, Mapping, Oscillator};
    let mut diagram = Diagram::default();
    for (kind, position) in [Keyboard, Mapping, Envelope, Lfo, Oscillator]
        .into_iter()
        .zip([
            pos2(30.0, 90.0),
            pos2(310.0, 25.0),
            pos2(310.0, 340.0),
            pos2(820.0, 55.0),
            pos2(1330.0, 220.0),
        ])
    {
        diagram.add_module(kind, position);
    }
    let edge = |node, port| Endpoint { node, port };
    for (source, target, notes) in [
        (
            edge(0, 0),
            edge(1, 0),
            "Keyboard position becomes the mapping input. Higher notes will produce a higher LFO speed, not a higher audio pitch.",
        ),
        (
            edge(0, 1),
            edge(2, 0),
            "Pressing a key opens the envelope gate; releasing it starts the release stage.",
        ),
        (
            edge(1, 0),
            edge(3, 0),
            "The mapped value is explicitly in Hz. It controls the LFO's rate over the 0.2–12 Hz range.",
        ),
        (
            edge(2, 0),
            edge(3, 1),
            "The envelope scales the LFO's depth. Its attack and release shape how the phase modulation develops.",
        ),
        (
            edge(3, 0),
            edge(4, 1),
            "The bipolar LFO output offsets oscillator phase. Connection amount defines the phase displacement in radians. This is not frequency modulation in Hz.",
        ),
    ] {
        let (index, _) = diagram.graph.connect(source, target);
        debug_assert_eq!(index, diagram.cable_notes.len());
        diagram.cable_notes.push(notes.into());
    }
    diagram.selected = Some(Selection::Cable(4));
    diagram
}

pub(super) fn route(
    diagram: &mut Diagram,
    source: (usize, usize),
    target: (usize, usize),
    depth: Option<f32>,
) {
    let socket = |(node, port), output| SocketId {
        endpoint: Endpoint { node, port },
        output,
    };
    let source = socket(source, true);
    let target = socket(target, false);
    assert!(
        diagram.compatible(source, target),
        "The example contains incompatible ports"
    );
    diagram.connect(source, target);
    if let Some(index) = diagram.connection(source.endpoint, target.endpoint)
        && let Some(amount) = &mut diagram.graph.cables[index].amount
        && let Some(depth) = depth
    {
        amount.value = depth;
    }
}

#[cfg(test)]
mod tests {
    use super::{ModuleKind, ModuleSettings, Waveform, starter};
    use crate::presentation::routing_sketch::instrument_file::{load, save};
    use anyhow::Result;

    #[test]
    fn starter_round_trips_a_keyed_subtractive_voice() -> Result<()> {
        use ModuleKind::{
            Envelope, Filter, Keyboard, LevelPan, Lfo, Master, NoteToPitch, Oscillator,
        };

        let starter = starter();
        for (index, node) in starter.nodes().enumerate() {
            assert!(
                !starter
                    .nodes()
                    .take(index)
                    .any(|other| other.rect().intersects(node.rect()))
            );
        }

        let directory = tempfile::tempdir()?;
        let path = directory.path().join("starter.madinstrument");
        save(&starter, &path)?;
        let restored = load(&path)?;
        assert!(restored.nodes().any(|node| {
            matches!(node.settings, ModuleSettings::Oscillator(value) if value.shape == Waveform::Saw)
        }));

        let routes: Vec<_> = restored
            .graph
            .cables
            .iter()
            .map(|cable| {
                (
                    restored.node(cable.source.node).kind(),
                    cable.source.port,
                    restored.node(cable.target.node).kind(),
                    cable.target.port,
                )
            })
            .collect();
        assert!(
            routes
                == [
                    (Keyboard, 0, NoteToPitch, 0),
                    (NoteToPitch, 0, Oscillator, 0),
                    (Oscillator, 0, Filter, 0),
                    (Filter, 0, LevelPan, 0),
                    (LevelPan, 0, Master, 0),
                    (Keyboard, 1, Envelope, 0),
                    (Envelope, 0, LevelPan, 1),
                    (Keyboard, 2, Oscillator, 2),
                    (Keyboard, 3, Filter, 1),
                    (Lfo, 0, Filter, 1),
                ]
        );
        let wheel_routes: Vec<_> = restored
            .graph
            .cables
            .iter()
            .filter_map(|cable| {
                let source = &restored.node(cable.source.node);
                let amount = cable.amount.as_ref()?;
                (source.kind() == Keyboard).then(|| {
                    let label = source.kind().ports(true)[cable.source.port].label;
                    (label, amount.value.to_bits(), amount.unit)
                })
            })
            .collect();
        assert_eq!(
            wheel_routes,
            [
                ("Pitch Bend", 2.0_f32.to_bits(), "st"),
                ("Mod Wheel (CC 1)", 2.0_f32.to_bits(), "oct"),
            ]
        );
        Ok(())
    }
}
