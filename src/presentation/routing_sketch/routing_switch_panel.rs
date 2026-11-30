//! Front-panel controls for routing switches and their source levels.

use eframe::egui;

use super::{
    cable_control,
    model::{Diagram, Endpoint, ModuleKind, ModuleSettings},
};
use crate::{
    instrument::controls::{Parameter, SwitchOutput},
    presentation::components::{ControlDensity, ControlSurface},
    voice_graph::SWITCH_OUTPUTS,
};

pub(super) fn compact_width(diagram: &Diagram, index: usize) -> f32 {
    let amounts = mixer_inputs(diagram, index).map(|_| 93.0).sum::<f32>();
    let switches = SwitchOutput::ALL
        .into_iter()
        .filter(|&output| switch_label(diagram, index, output).is_some())
        .map(|_| 82.0)
        .sum::<f32>();
    94.0_f32.max(amounts).max(switches)
}

fn mixer_inputs(diagram: &Diagram, index: usize) -> impl Iterator<Item = usize> + '_ {
    let mixer = diagram
        .incoming(Endpoint {
            node: index,
            port: 0,
        })
        .map(|cable| diagram.graph.cables[cable].source.node)
        .filter(|&source| diagram.node(source).kind() == ModuleKind::ControlMixer);
    diagram
        .graph
        .cables
        .iter()
        .enumerate()
        .filter_map(move |(cable, connection)| {
            (mixer == Some(connection.target.node)).then_some(cable)
        })
}

pub(super) fn show(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    diagram: &mut Diagram,
    index: usize,
) {
    let labels = switch_labels(diagram, index);
    let amounts: Vec<_> = match surface.density {
        ControlDensity::Compact => mixer_inputs(diagram, index).collect(),
        ControlDensity::Standard => Vec::new(),
    };
    let ModuleSettings::RoutingSwitch(enabled) = &mut diagram.graph.modules[index] else {
        unreachable!("A routing switch panel requires a routing switch")
    };
    show_switch(
        ui,
        surface,
        enabled,
        labels.each_ref().map(Option::as_deref),
    );
    show_amounts(ui, surface, diagram, &amounts);
}

fn show_amounts(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    diagram: &mut Diagram,
    cables: &[usize],
) {
    let Ok(count) = u16::try_from(cables.len()) else {
        unreachable!("A mixer cannot compile that many inputs")
    };
    for (column, &index) in (0_u16..).zip(cables) {
        let source = diagram.graph.cables[index].source;
        let label = diagram.node(source.node).label().to_uppercase();
        let Some(amount) = &diagram.graph.cables[index].amount else {
            unreachable!("A control mixer input cable has an amount")
        };
        let text = format!("{:+.0}%", 100.0 * amount.value);
        let rect = surface.knob_slot(egui::Rect::NOTHING, column, count);
        cable_control::show_amount(ui, surface, diagram, index, rect, &label, text);
    }
}

fn switch_labels(diagram: &Diagram, index: usize) -> [Option<String>; SWITCH_OUTPUTS] {
    let outputs = SwitchOutput::ALL;
    let labels = outputs.map(|output| switch_label(diagram, index, output));
    outputs.map(|output| {
        let label = labels[output.index()]?;
        let shared_label = labels
            .iter()
            .filter(|candidate| **candidate == Some(label))
            .count()
            > 1;
        if (shared_label || label == "Control in")
            && let Some(target) = diagram.graph.cables.iter().find(|cable| {
                cable.source
                    == (Endpoint {
                        node: index,
                        port: output.index(),
                    })
            })
        {
            return Some(diagram.node(target.target.node).label().to_owned());
        }
        Some(label.to_owned())
    })
}

fn switch_label(diagram: &Diagram, node: usize, output: SwitchOutput) -> Option<&'static str> {
    let port = output.index();
    let mut targets = diagram
        .graph
        .cables
        .iter()
        .filter(|cable| cable.source == (Endpoint { node, port }))
        .map(|cable| {
            let port = &diagram.graph.kind(cable.target.node).ports(false)[cable.target.port];
            port.label
                .split_once(" · ")
                .map_or(port.label, |(label, _)| label)
        });
    let label = targets.next()?;
    Some(if targets.all(|target| target == label) {
        label
    } else {
        ModuleKind::RoutingSwitch.ports(true)[port].label
    })
}

fn show_switch(
    ui: &mut egui::Ui,
    surface: &ControlSurface<'_>,
    enabled: &mut [bool; SWITCH_OUTPUTS],
    labels: [Option<&str>; SWITCH_OUTPUTS],
) {
    let count: u16 = labels.iter().map(|label| u16::from(label.is_some())).sum();
    let mut connected_column = 0;
    for (column, ((output, active), label)) in
        (0_u16..).zip(SwitchOutput::ALL.into_iter().zip(enabled).zip(labels))
    {
        let label = match (surface.density, label) {
            (_, Some(label)) => label,
            (ControlDensity::Standard, None) => {
                ModuleKind::RoutingSwitch.ports(true)[output.index()].label
            }
            (ControlDensity::Compact, None) => continue,
        };
        let card = surface.area(12.0 + f32::from(column) * 133.0, 72.0, 129.0, 28.0);
        let rect = surface.choice_slot(card, connected_column, count);
        connected_column += 1;
        if surface.choice(
            ui,
            rect,
            &label.to_ascii_uppercase(),
            *active,
            Parameter::RoutingOutput(output),
        ) {
            *active = !*active;
        }
    }
}
