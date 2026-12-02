use super::{Diagram, ModuleKind, ModuleSettings, route};
use crate::{
    envelope::Curve,
    filter::Response,
    instrument::{
        EnvelopeParameters, FilterParameters, LfoParameters,
        document::{PanelLayout, PanelSection},
    },
    lfo::Shape,
    percussion::{Mode, Settings},
    playback::KeyboardMode,
};
use eframe::egui::pos2;

pub(in crate::presentation::routing_sketch) fn syncussion() -> Diagram {
    let mut diagram = Diagram::default();
    diagram.appearance.finish = Some(crate::instrument::document::Finish::FieldUnit);
    diagram.graph.keyboard.mode = KeyboardMode::Pads;
    let pads = diagram.add_module(ModuleKind::Keyboard, pos2(0.0, 450.0));
    diagram.node_views[pads].title = "Drum pads".into();

    let (kick, channel_one) = add_channel(
        &mut diagram,
        pads,
        0.0,
        Channel {
            number: 1,
            source: Settings::default(),
            decay_ms: 190.0,
            width: 0.56,
            pan: 0.5,
        },
    );
    let (metal, channel_two) = add_channel(
        &mut diagram,
        pads,
        760.0,
        Channel {
            number: 2,
            source: Settings {
                mode: Mode::FmNoise,
                tune: 0.46,
                sweep_range: 0.2,
                ..Settings::default()
            },
            decay_ms: 135.0,
            width: 0.69,
            pan: 0.5,
        },
    );
    let mixer = diagram.add_module(ModuleKind::Mixer, pos2(1950.0, 465.0));
    let master = diagram.add_module(ModuleKind::Master, pos2(2210.0, 465.0));
    for (from, to) in [
        ((kick, 0), (mixer, 0)),
        ((metal, 0), (mixer, 1)),
        ((mixer, 0), (master, 0)),
    ] {
        route(&mut diagram, from, to, None);
    }

    diagram.panel = Some(PanelLayout {
        sections: vec![channel_one, channel_two],
    });
    diagram.selected = None;
    diagram
}

#[derive(Clone, Copy)]
struct Channel {
    number: u8,
    source: Settings,
    decay_ms: f32,
    width: f32,
    pan: f32,
}

fn add_channel(
    diagram: &mut Diagram,
    pads: usize,
    top: f32,
    channel: Channel,
) -> (usize, PanelSection) {
    use ModuleKind::{Envelope, Filter, LevelPan, Lfo, Percussion, RoutingSwitch};
    let mut add = |kind, x, y, title: &str| {
        let node = diagram.add_module(kind, pos2(x, top + y));
        diagram.node_views[node].title = format!("{title} {}", channel.number);
        node
    };
    let lfo = add(Lfo, 300.0, 25.0, "Pitch LFO");
    let hold = add(RoutingSwitch, 775.0, 25.0, "Sample & hold");
    let tone = add(Percussion, 775.0, 275.0, "Percussion source");
    let env = add(Envelope, 300.0, 490.0, "Decay");
    let filter = add(Filter, 1250.0, 275.0, "Width");
    let output = add(LevelPan, 1610.0, 275.0, "Output");
    diagram.graph.modules[tone] = ModuleSettings::Percussion(channel.source);
    diagram.graph.modules[lfo] = ModuleSettings::Lfo(LfoParameters {
        shape: Shape::Triangle,
        shared: true,
        wide_rate: true,
        rate: 0.5,
        depth: 0.0,
        ..LfoParameters::default()
    });
    diagram.graph.modules[env] = ModuleSettings::Envelope(EnvelopeParameters {
        one_shot: true,
        curve: Curve::Exponential,
        ..EnvelopeParameters::from_times(1.0, channel.decay_ms, 0.0, 1.0)
    });
    diagram.graph.modules[filter] = ModuleSettings::Filter(FilterParameters {
        cutoff: channel.width,
        response: Response::LowPass24,
        ..FilterParameters::default()
    });
    diagram.graph.modules[output] = ModuleSettings::LevelPan {
        level: 0.98,
        pan: channel.pan,
    };
    for (from, to, amount) in [
        ((pads, 1), (tone, 0), None),
        ((pads, 1), (env, 0), None),
        ((lfo, 0), (tone, 1), Some(7.0)),
        ((lfo, 1), (hold, 0), None),
        ((hold, 0), (tone, 1), Some(7.0)),
        ((tone, 0), (filter, 0), None),
        ((env, 0), (filter, 1), Some(1.25)),
        ((tone, 1), (filter, 1), Some(1.5)),
        ((env, 0), (output, 1), None),
        ((filter, 0), (output, 0), None),
    ] {
        route(diagram, from, to, amount);
    }
    (
        output,
        PanelSection {
            title: format!("Channel {}", channel.number),
            modules: vec![tone, filter, env, lfo, hold, output],
        },
    )
}
