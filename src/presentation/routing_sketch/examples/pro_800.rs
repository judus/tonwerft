use super::{Diagram, ModuleKind, ModuleSettings, route};
use crate::{
    application::audition::{
        FILTER_TRACKING_INPUT, OSCILLATOR_CYCLE_OUTPUT, OSCILLATOR_MOD_OUTPUT,
        OSCILLATOR_PITCH_OFFSET_INPUT, OSCILLATOR_SYNC_INPUT,
    },
    envelope::Curve,
    filter::{KeyTracking, Response},
    instrument::{
        EnvelopeParameters, FilterParameters, LfoParameters, OscillatorParameters,
        document::{PanelLayout, PanelSection},
    },
    lfo::Shape,
    oscillator::Waveform,
};
use eframe::egui::pos2;

pub(in crate::presentation::routing_sketch) fn pro_800() -> Diagram {
    use ModuleKind::{
        ControlMixer, Envelope, Filter, Keyboard, LevelPan, Lfo, Master, MonoMixer, Noise,
        NoteToPitch, Oscillator, RoutingSwitch,
    };

    let mut diagram = Diagram::default();
    diagram.appearance.finish = Some(crate::instrument::document::Finish::LabTerminal);
    let mut add = |kind, x, y, title: &str| {
        let node = diagram.add_module(kind, pos2(x, y));
        diagram.node_views[node].title = title.into();
        node
    };
    let keys = add(Keyboard, 0.0, 340.0, "Keyboard");
    let pitch = add(NoteToPitch, 245.0, 90.0, "Keyboard tuning");
    let lfo = add(Lfo, 245.0, 360.0, "LFO");
    let switch = add(RoutingSwitch, 750.0, -250.0, "LFO routes");
    let targets = add(RoutingSwitch, 265.0, -250.0, "LFO targets");
    let wheel = add(RoutingSwitch, -280.0, -250.0, "Wheel targets");
    let vibrato = add(Lfo, -280.0, 0.0, "Vibrato");
    let poly_mod = add(RoutingSwitch, 1505.0, 0.0, "Poly-Mod");
    let poly_sources = add(ControlMixer, 1250.0, -275.0, "Poly-Mod source mix");
    let osc_b = add(Oscillator, 750.0, 30.0, "Oscillator B");
    let osc_a = add(Oscillator, 750.0, 610.0, "Oscillator A");
    let noise = add(Noise, 1150.0, 1190.0, "White noise");
    let mixer = add(MonoMixer, 1420.0, 330.0, "Oscillator and noise levels");
    let filter_env = add(Envelope, 1410.0, 660.0, "Filter envelope");
    let filter = add(Filter, 1900.0, 330.0, "Low-pass filter");
    let amp_env = add(Envelope, 1900.0, 715.0, "Amp envelope");
    let amp = add(LevelPan, 2400.0, 330.0, "Amplifier");
    let master = add(Master, 2700.0, 330.0, "Master output");

    configure(
        &mut diagram,
        [
            osc_a, osc_b, lfo, switch, mixer, filter, filter_env, amp_env, amp,
        ],
    );

    diagram.graph.modules[targets] = ModuleSettings::RoutingSwitch([true, true, false]);
    diagram.graph.modules[wheel] = ModuleSettings::RoutingSwitch([true, false, false]);
    diagram.graph.modules[vibrato] = ModuleSettings::Lfo(LfoParameters {
        shared: true,
        depth: 0.0,
        ..LfoParameters::with_rate(5.0)
    });
    for (source, target) in [
        ((keys, 0), (pitch, 0)),
        ((lfo, 0), (switch, 0)),
        ((switch, 0), (targets, 0)),
        ((keys, 3), (wheel, 0)),
        ((poly_sources, 0), (poly_mod, 0)),
        ((keys, 0), (filter, FILTER_TRACKING_INPUT)),
        ((keys, 1), (filter_env, 0)),
        ((keys, 1), (amp_env, 0)),
        ((pitch, 0), (osc_a, 0)),
        ((pitch, 0), (osc_b, 0)),
        (
            (osc_b, OSCILLATOR_CYCLE_OUTPUT),
            (osc_a, OSCILLATOR_SYNC_INPUT),
        ),
        ((osc_a, 0), (mixer, 0)),
        ((osc_b, 0), (mixer, 1)),
        ((noise, 0), (mixer, 2)),
        ((mixer, 0), (filter, 0)),
        ((filter, 0), (amp, 0)),
        ((amp_env, 0), (amp, 1)),
        ((amp, 0), (master, 0)),
    ] {
        route(&mut diagram, source, target, None);
    }
    for (port, oscillator) in [osc_a, osc_b].into_iter().enumerate() {
        let pitch = (oscillator, OSCILLATOR_PITCH_OFFSET_INPUT);
        route(&mut diagram, (keys, 2), pitch, Some(2.0));
        route(&mut diagram, (targets, port), pitch, Some(3.0));
        route(&mut diagram, (vibrato, 0), pitch, Some(0.75));
        route(&mut diagram, (switch, 1), (oscillator, 3), Some(24.0));
    }
    for (source, target, depth) in [
        ((wheel, 0), (lfo, 1), 0.7),
        ((wheel, 1), (vibrato, 1), 1.0),
        ((targets, 2), (amp, 2), 0.75),
        ((filter_env, 0), (filter, 1), 1.5),
        ((switch, 2), (filter, 1), 2.0),
        ((filter_env, 0), (poly_sources, 0), 0.65),
        ((osc_b, OSCILLATOR_MOD_OUTPUT), (poly_sources, 0), 0.40),
        ((poly_mod, 0), (osc_a, OSCILLATOR_PITCH_OFFSET_INPUT), 6.0),
        ((poly_mod, 1), (filter, 1), 1.5),
    ] {
        route(&mut diagram, source, target, Some(depth));
    }
    diagram.panel = Some(PanelLayout {
        sections: vec![PanelSection {
            title: "Voice controls".into(),
            modules: vec![
                osc_a, osc_b, filter, mixer, filter_env, amp_env, lfo, switch, targets, poly_mod,
                vibrato, wheel, pitch, amp,
            ],
        }],
    });
    diagram.selected = None;
    diagram
}

fn configure(
    diagram: &mut Diagram,
    [
        osc_a,
        osc_b,
        lfo,
        switch,
        mixer,
        filter,
        filter_env,
        amp_env,
        amp,
    ]: [usize; 9],
) {
    diagram.graph.modules[osc_a] = ModuleSettings::Oscillator(OscillatorParameters {
        shape: Waveform::COMBINED_SAW,
        sync_enabled: false,
        level: 0.9,
        ..OscillatorParameters::default()
    });
    diagram.graph.modules[osc_b] = ModuleSettings::Oscillator(OscillatorParameters {
        shape: Waveform::Combined {
            saw: false,
            triangle: false,
            pulse: true,
        },
        level: 0.9,
        detune: 5.0,
        pulse_width: 0.4,
        ..OscillatorParameters::default()
    });
    diagram.graph.modules[lfo] = ModuleSettings::Lfo(LfoParameters {
        shape: Shape::Triangle,
        shared: true,
        depth: 0.3,
        ..LfoParameters::with_rate(0.75)
    });
    diagram.graph.modules[switch] = ModuleSettings::RoutingSwitch([false, true, false]);
    diagram.graph.modules[mixer] = ModuleSettings::MonoMixer([0.8, 0.78, 0.0]);
    diagram.graph.modules[filter] = ModuleSettings::Filter(FilterParameters {
        response: Response::ResonantLowPass24,
        tracking: KeyTracking::Half,
        resonance: 0.16,
        ..FilterParameters::default()
    });
    diagram.graph.modules[amp] = ModuleSettings::LevelPan {
        level: 0.87,
        pan: 0.5,
    };
    diagram.graph.modules[filter_env] = ModuleSettings::Envelope(EnvelopeParameters {
        curve: Curve::Exponential,
        ..EnvelopeParameters::from_times(12.0, 330.0, 0.3, 300.0)
    });
    diagram.graph.modules[amp_env] = ModuleSettings::Envelope(EnvelopeParameters {
        curve: Curve::Exponential,
        ..EnvelopeParameters::from_times(9.0, 250.0, 0.72, 220.0)
    });
}
