//! An editable routing example inspired by Atlas Sound Lab's stereo one-shot workbench.

use super::{
    examples::route,
    model::{Diagram, ModuleKind, ModuleSettings, Selection},
};
use crate::oscillator::Waveform;
use eframe::egui::pos2;

pub(super) fn example() -> Diagram {
    use ModuleKind::{Effects, GatePulse, Master, Mixer};
    let mut diagram = Diagram::default();
    let gate = diagram.add_module(GatePulse, pos2(0.0, 760.0));
    let mixer = diagram.add_module(Mixer, pos2(2800.0, 760.0));
    let effects = diagram.add_module(Effects, pos2(3110.0, 760.0));
    let master = diagram.add_module(Master, pos2(3420.0, 760.0));

    for (row, voice) in [(0, Voice::Sting), (1, Voice::Body), (2, Voice::Transient)] {
        let lfo = add_layer(&mut diagram, gate, mixer, row, voice);
        match voice {
            Voice::Sting => route(&mut diagram, (lfo, 0), (effects, 1), Some(14.0)),
            Voice::Body => route(&mut diagram, (lfo, 0), (effects, 1), Some(-6.0)),
            Voice::Transient => {}
        }
    }
    route(&mut diagram, (mixer, 0), (effects, 0), None);
    route(&mut diagram, (effects, 0), (master, 0), None);
    diagram.selected = Some(Selection::node(effects));
    diagram
}

#[derive(Clone, Copy)]
enum Voice {
    Sting,
    Body,
    Transient,
}

fn add_layer(diagram: &mut Diagram, gate: usize, mixer: usize, row: u16, voice: Voice) -> usize {
    use ModuleKind::{Envelope, Filter, LevelPan, Lfo, Noise, Oscillator, PitchSweep};
    let y = f32::from(row) * 530.0;
    let number = row + 1;
    let envelope = named(diagram, Envelope, 310.0, y, format!("{number} · Envelope"));
    let filter = named(
        diagram,
        Filter,
        2280.0,
        y + 232.0,
        format!("{number} · Filter"),
    );
    let level = named(
        diagram,
        LevelPan,
        2650.0,
        y + 232.0,
        format!("{number} · Level / pan"),
    );
    let lfo = named(diagram, Lfo, 1115.0, y + 22.0, format!("{number} · LFO"));

    let source = match voice {
        Voice::Transient => named(diagram, Noise, 1640.0, y + 232.0, "3 · Noise".into()),
        Voice::Sting | Voice::Body => {
            let sweep = named(
                diagram,
                PitchSweep,
                825.0,
                y + 232.0,
                format!("{number} · Pitch sweep"),
            );
            let oscillator = named(
                diagram,
                Oscillator,
                1640.0,
                y,
                format!("{number} · Oscillator"),
            );
            if let ModuleSettings::Oscillator(preview) = &mut diagram.graph.modules[oscillator] {
                let (shape, pitch) = match voice {
                    Voice::Sting => (Waveform::Pulse, 1800.0_f32),
                    _ => (Waveform::Sine, 900.0_f32),
                };
                preview.shape = shape;
                preview.pitch = (pitch / 20.0).log10() / 2.0;
            }
            route(diagram, (gate, 0), (sweep, 0), None);
            route(diagram, (sweep, 0), (oscillator, 0), None);
            oscillator
        }
    };

    route(diagram, (gate, 0), (envelope, 0), None);
    route(diagram, (source, 0), (filter, 0), None);
    route(diagram, (filter, 0), (level, 0), None);
    route(diagram, (envelope, 0), (level, 1), None);
    route(diagram, (level, 0), (mixer, usize::from(row)), None);
    match voice {
        Voice::Sting => route(diagram, (lfo, 0), (source, 2), Some(2.0)),
        Voice::Body => route(diagram, (lfo, 0), (filter, 1), Some(0.8)),
        Voice::Transient => route(diagram, (lfo, 0), (filter, 1), Some(0.4)),
    }
    lfo
}

fn named(diagram: &mut Diagram, kind: ModuleKind, x: f32, y: f32, title: String) -> usize {
    let index = diagram.add_module(kind, pos2(x, y));
    diagram.node_views[index].title = title;
    index
}

#[cfg(test)]
mod tests {
    use super::{ModuleKind, example};
    use crate::presentation::routing_sketch::{
        instrument_file::{load, save},
        model::{Endpoint, SocketId},
    };
    use anyhow::{Context, Result};

    #[test]
    fn example_round_trips_three_layers_and_the_shared_echo_routes() -> Result<()> {
        let patch = example();
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("sound lab.madinstrument");
        save(&patch, &file)?;
        let restored = load(&file)?;
        let mixer = restored
            .nodes()
            .position(|node| node.kind() == ModuleKind::Mixer)
            .context("Missing mixer")?;
        for port in 0..3 {
            let index = restored
                .incoming(Endpoint { node: mixer, port })
                .context("Layer does not reach the mixer")?;
            assert!(
                restored
                    .node(restored.graph.cables[index].source.node)
                    .kind()
                    == ModuleKind::LevelPan
            );
        }
        let effects = restored
            .nodes()
            .position(|node| node.kind() == ModuleKind::Effects)
            .context("Missing shared FX")?;
        let depths = restored
            .graph
            .cables
            .iter()
            .filter(|cable| {
                cable.target
                    == Endpoint {
                        node: effects,
                        port: 1,
                    }
            })
            .map(|cable| cable.amount.as_ref().map(|amount| amount.value.to_bits()))
            .collect::<Vec<_>>();
        assert_eq!(
            depths,
            [Some(14.0_f32.to_bits()), Some((-6.0_f32).to_bits())]
        );
        Ok(())
    }

    #[test]
    fn adding_a_shared_modulator_does_not_replace_or_duplicate_existing_sources() -> Result<()> {
        let mut patch = example();
        let effects = patch
            .nodes()
            .position(|node| node.kind() == ModuleKind::Effects)
            .context("Missing shared FX")?;
        let target = SocketId {
            endpoint: Endpoint {
                node: effects,
                port: 1,
            },
            output: false,
        };
        let lfo = patch
            .nodes()
            .rposition(|node| node.kind() == ModuleKind::Lfo)
            .context("Missing LFO")?;
        let source = SocketId {
            endpoint: Endpoint { node: lfo, port: 0 },
            output: true,
        };
        patch.connect(target, source);
        patch.connect(source, target);
        assert_eq!(
            patch
                .graph
                .cables
                .iter()
                .filter(|cable| cable.target == target.endpoint)
                .count(),
            3
        );
        assert_eq!(
            patch
                .graph
                .cables
                .iter()
                .filter(|cable| cable.target == target.endpoint && cable.source == source.endpoint)
                .count(),
            1
        );
        Ok(())
    }
}
