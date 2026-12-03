//! Patch-owned module order and first-pass faceplate grouping.

use std::collections::BTreeSet;

use super::model::{Connection, Diagram, ModuleKind, Signal};

pub(super) use crate::instrument::document::{PanelLayout, PanelSection};

impl PanelLayout {
    pub(super) fn generate(diagram: &Diagram) -> Self {
        let order = ordered_controls(diagram);
        let roots = layer_roots(diagram);
        let mut sections = Vec::new();
        if roots.len() < 2 {
            push_section(&mut sections, "Modules".into(), order);
            return Self { sections };
        }

        let mut incoming = vec![Vec::new(); diagram.nodes().len()];
        for cable in &diagram.graph.cables {
            incoming[cable.target.node].push(cable.source.node);
        }
        let mut memberships = vec![Vec::new(); diagram.nodes().len()];
        for (layer, &(_, root)) in roots.iter().enumerate() {
            let mut pending = vec![root];
            while let Some(node) = pending.pop() {
                if memberships[node].last() != Some(&layer) {
                    memberships[node].push(layer);
                    pending.extend(incoming[node].iter().copied());
                }
            }
        }

        for (layer, &(port, _)) in roots.iter().enumerate() {
            let modules = order
                .iter()
                .copied()
                .filter(|&node| memberships[node].as_slice() == [layer])
                .collect();
            push_section(&mut sections, format!("Layer {}", port + 1), modules);
        }
        let (shared, other): (Vec<_>, Vec<_>) = order
            .into_iter()
            .filter(|&node| memberships[node].len() != 1)
            .partition(|&node| !memberships[node].is_empty());
        push_section(&mut sections, "Shared".into(), shared);
        push_section(&mut sections, "Other".into(), other);
        Self { sections }
    }

    pub(super) fn append(&mut self, index: usize) {
        if let Some(section) = self.sections.last_mut() {
            section.modules.push(index);
        } else {
            push_section(&mut self.sections, "Modules".into(), vec![index]);
        }
    }

    pub(super) fn remove_node(&mut self, removed: usize) {
        for section in &mut self.sections {
            section.modules.retain_mut(|module| {
                if *module == removed {
                    return false;
                }
                *module -= usize::from(*module > removed);
                true
            });
        }
        self.sections.retain(|section| !section.modules.is_empty());
    }

    pub(super) fn move_module(&mut self, module: usize, section: usize, slot: usize) {
        let Some((from_section, from_slot)) =
            self.sections
                .iter()
                .enumerate()
                .find_map(|(index, section)| {
                    section
                        .modules
                        .iter()
                        .position(|&node| node == module)
                        .map(|position| (index, position))
                })
        else {
            return;
        };
        self.sections[from_section].modules.remove(from_slot);
        let slot = slot - usize::from(from_section == section && from_slot < slot);
        self.sections[section].modules.insert(slot, module);
        self.sections.retain(|section| !section.modules.is_empty());
    }
}

fn push_section(sections: &mut Vec<PanelSection>, title: String, modules: Vec<usize>) {
    if !modules.is_empty() {
        sections.push(PanelSection { title, modules });
    }
}

fn layer_roots(diagram: &Diagram) -> Vec<(usize, usize)> {
    let mut masters = diagram
        .nodes()
        .enumerate()
        .filter(|(_, node)| node.kind() == ModuleKind::Master);
    let Some((mut node, _)) = masters.next() else {
        return Vec::new();
    };
    if masters.next().is_some() {
        return Vec::new();
    }
    let mut seen = BTreeSet::new();
    while seen.insert(node) {
        let mut incoming =
            diagram.graph.cables.iter().filter(|cable| {
                cable.target.node == node && signal(diagram, cable) == Signal::Stereo
            });
        if diagram.node(node).kind() == ModuleKind::Mixer {
            let mut roots: Vec<_> = incoming.map(|c| (c.target.port, c.source.node)).collect();
            roots.sort_unstable();
            return roots;
        }
        let Some(cable) = incoming.next() else {
            break;
        };
        if incoming.next().is_some() {
            break;
        }
        node = cable.source.node;
    }
    Vec::new()
}

fn signal(diagram: &Diagram, cable: &Connection) -> Signal {
    diagram.node(cable.source.node).kind().ports(true)[cable.source.port].signal
}

fn ordered_controls(diagram: &Diagram) -> Vec<usize> {
    let mut incoming = vec![0; diagram.nodes().len()];
    let mut outgoing = vec![Vec::new(); diagram.nodes().len()];
    let key = |index: usize| (role(diagram.node(index).kind()), index);
    let mut pending: BTreeSet<_> = diagram
        .nodes()
        .enumerate()
        .filter(|(_, node)| node.kind().has_controls())
        .map(|(index, _)| key(index))
        .collect();

    for cable in &diagram.graph.cables {
        if matches!(
            signal(diagram, cable),
            Signal::Audio | Signal::Stereo | Signal::Sync
        ) && pending.contains(&key(cable.source.node))
            && pending.contains(&key(cable.target.node))
        {
            incoming[cable.target.node] += 1;
            outgoing[cable.source.node].push(cable.target.node);
        }
    }
    let mut ready: BTreeSet<_> = pending
        .iter()
        .copied()
        .filter(|&(_, node)| incoming[node] == 0)
        .collect();
    let mut order = Vec::with_capacity(pending.len());
    while let Some(entry @ (_, node)) = ready.pop_first() {
        pending.remove(&entry);
        order.push(node);
        for &next in &outgoing[node] {
            incoming[next] -= 1;
            if incoming[next] == 0 {
                ready.insert(key(next));
            }
        }
    }
    // Cyclic sketches still get every control in stable role and patch order.
    order.extend(pending.into_iter().map(|(_, node)| node));
    order
}

const fn role(kind: ModuleKind) -> u8 {
    match kind {
        ModuleKind::Oscillator | ModuleKind::Percussion | ModuleKind::RoutingSwitch => 0,
        ModuleKind::MonoMixer | ModuleKind::Filter => 1,
        ModuleKind::Envelope | ModuleKind::Lfo | ModuleKind::PitchSweep => 2,
        ModuleKind::LevelPan => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Pos2;

    use super::{Diagram, ModuleKind, PanelLayout};
    use crate::presentation::routing_sketch::examples;

    #[test]
    fn automatic_order_respects_audio_flow_and_places_cyclic_controls_once() {
        let mut patch = Diagram::default();
        let first = patch.add_module(ModuleKind::Filter, Pos2::ZERO);
        let second = patch.add_module(ModuleKind::Filter, Pos2::ZERO);
        let mixer = patch.add_module(ModuleKind::MonoMixer, Pos2::ZERO);
        let oscillator = patch.add_module(ModuleKind::Oscillator, Pos2::ZERO);
        examples::route(&mut patch, (oscillator, 0), (mixer, 0), None);
        examples::route(&mut patch, (mixer, 0), (first, 0), None);
        examples::route(&mut patch, (first, 0), (second, 0), None);

        let layout = PanelLayout::generate(&patch);
        assert_eq!(
            layout.sections[0].modules,
            [oscillator, mixer, first, second]
        );

        patch.remove(super::super::model::EditTarget::Cable(1));
        examples::route(&mut patch, (second, 0), (first, 0), None);
        let layout = PanelLayout::generate(&patch);
        assert_eq!(
            layout.sections[0].modules,
            [oscillator, mixer, first, second]
        );
    }

    #[test]
    fn effect_modules_appear_on_the_generated_and_authored_front_panel() {
        let mut diagram = Diagram::default();
        let chorus = diagram.add_module(ModuleKind::Chorus, Pos2::ZERO);
        assert_eq!(
            PanelLayout::generate(&diagram).sections[0].modules,
            [chorus]
        );

        diagram.panel = Some(PanelLayout::generate(&diagram));
        let compressor = diagram.add_module(ModuleKind::Compressor, Pos2::ZERO);
        assert_eq!(
            PanelLayout::generate(&diagram).sections[0].modules,
            [chorus, compressor]
        );
        assert_eq!(
            diagram
                .panel
                .as_ref()
                .map(|panel| panel.sections[0].modules.as_slice()),
            Some([chorus, compressor].as_slice())
        );
    }

    #[test]
    fn an_authored_layout_appends_new_controls_and_rebases_indexes_on_delete() {
        let mut patch = Diagram::default();
        let first = patch.add_module(ModuleKind::Filter, Pos2::ZERO);
        let second = patch.add_module(ModuleKind::Oscillator, Pos2::ZERO);
        let mut layout = PanelLayout::generate(&patch);
        layout.move_module(first, 0, 0);
        patch.panel = Some(layout);
        let third = patch.add_module(ModuleKind::Lfo, Pos2::ZERO);
        assert_eq!(
            patch
                .panel
                .as_ref()
                .map(|panel| panel.sections[0].modules.as_slice()),
            Some([first, second, third].as_slice())
        );
        patch.remove(super::super::model::EditTarget::Node(second));
        assert_eq!(
            patch
                .panel
                .as_ref()
                .map(|panel| panel.sections[0].modules.as_slice()),
            Some([0, 1].as_slice())
        );
        assert!(patch.node(1).kind() == ModuleKind::Lfo);
    }
}
