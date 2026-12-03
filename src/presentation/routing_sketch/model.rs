//! Canvas geometry and editor interaction state for an instrument graph.
use super::{canvas_geometry::snap_node, panel_layout::PanelLayout};
pub(super) use crate::instrument::{Connection, Endpoint, ModuleKind, ModuleSettings, Signal};
use crate::{
    instrument::{InstrumentGraph, Port, document::Appearance},
    presentation::theme,
};
use eframe::egui::{self, Color32, Pos2, Rect};
impl Signal {
    pub(super) const fn color(self) -> Color32 {
        match self {
            Self::Note => theme::NOTE,
            Self::Gate => theme::GATE,
            Self::Sync => theme::SYNC,
            Self::Control | Self::Hertz => theme::ACCENT,
            Self::Audio | Self::Stereo => theme::AUDIO,
        }
    }
}

const PORT_STEP: f32 = 28.0;
impl ModuleKind {
    pub(super) const fn has_controls(self) -> bool {
        matches!(
            self,
            Self::Envelope
                | Self::Lfo
                | Self::RoutingSwitch
                | Self::Delay
                | Self::Reverb
                | Self::Chorus
                | Self::Compressor
                | Self::Oscillator
                | Self::Filter
                | Self::PitchSweep
                | Self::Percussion
                | Self::MonoMixer
                | Self::NoteToPitch
                | Self::LevelPan
        )
    }

    pub(super) const fn size(self) -> egui::Vec2 {
        match self {
            Self::Oscillator => egui::vec2(586.0, 546.0),
            Self::Envelope | Self::Lfo => egui::vec2(440.0, 462.0),
            Self::Mixer | Self::LevelPan => egui::vec2(230.0, 260.0),
            Self::PitchSweep => egui::vec2(320.0, 242.0),
            Self::Percussion => egui::vec2(440.0, 294.0),
            Self::Filter => egui::vec2(310.0, 330.0),
            Self::RoutingSwitch => egui::vec2(420.0, 220.0),
            Self::Delay | Self::Reverb | Self::Chorus | Self::Compressor => {
                egui::vec2(440.0, 330.0)
            }
            Self::MonoMixer => egui::vec2(320.0, 280.0),
            _ => egui::vec2(210.0, 242.0),
        }
    }

    const fn port_top(self) -> f32 {
        match self {
            Self::Keyboard => 140.0,
            Self::Filter => 248.0,
            Self::Delay | Self::Reverb | Self::Chorus | Self::Compressor => 282.0,
            Self::RoutingSwitch => 133.0,
            Self::PitchSweep | Self::MonoMixer | Self::LevelPan => 198.0,
            Self::Percussion => 235.0,
            Self::Sequencer => 158.0,
            Self::Envelope | Self::Lfo | Self::Oscillator => 408.0,
            _ => 176.0,
        }
    }

    fn port_offset(self, output: bool, port: usize) -> egui::Vec2 {
        if self == Self::Keyboard {
            // The gate sits below the controllers. Saved cables still index Note, Gate, then wheels.
            return egui::vec2(self.size().x, [140.0, 224.0, 168.0, 196.0][port]);
        }
        let mut y = self.port_top();
        for _ in 0..port {
            y += PORT_STEP;
        }
        egui::vec2(if output { self.size().x } else { 0.0 }, y)
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct NodePresentation {
    pub(super) title: String,
    pub(super) position: Pos2,
    pub(super) appearance: Appearance,
}

pub(super) struct NodeView<'a> {
    pub(super) title: &'a str,
    pub(super) position: Pos2,
    pub(super) settings: ModuleSettings,
    pub(super) appearance: &'a Appearance,
}

impl<'a> NodeView<'a> {
    pub(super) fn label(&self) -> &'a str {
        self.appearance.label_or(self.title)
    }

    pub(super) const fn kind(&self) -> ModuleKind {
        self.settings.kind()
    }

    pub(super) const fn size(&self) -> egui::Vec2 {
        self.kind().size()
    }

    pub(super) fn rect(&self) -> Rect {
        Rect::from_min_size(self.position, self.size())
    }

    pub(super) fn faceplate_rect(&self) -> Rect {
        let face_height = self.kind().port_top() - PORT_STEP * 0.5;
        Rect::from_min_size(self.position, egui::vec2(self.size().x, face_height))
    }

    pub(super) fn port_edge(&self, output: bool, port: usize) -> Pos2 {
        self.position + self.kind().port_offset(output, port)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct SocketId {
    pub(super) endpoint: Endpoint,
    pub(super) output: bool,
}

#[derive(Clone, Copy)]
pub(super) struct NewPort {
    pub(super) kind: ModuleKind,
    pub(super) index: usize,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Selection {
    Nodes(Vec<usize>),
    Cable(usize),
}

impl Selection {
    pub(super) fn node(index: usize) -> Self {
        Self::Nodes(vec![index])
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EditTarget {
    Node(usize),
    Cable(usize),
}

impl EditTarget {
    pub(super) fn selection(self) -> Selection {
        match self {
            Self::Node(index) => Selection::node(index),
            Self::Cable(index) => Selection::Cable(index),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Diagram {
    pub(super) instrument_id: Option<uuid::Uuid>,
    pub(super) appearance: Appearance,
    pub(super) graph: InstrumentGraph,
    pub(super) node_views: Vec<NodePresentation>,
    pub(super) cable_notes: Vec<String>,
    pub(super) panel: Option<PanelLayout>,
    pub(super) selected: Option<Selection>,
}

impl Diagram {
    pub(super) fn patch_owner(&self) -> uuid::Uuid {
        self.instrument_id.unwrap_or_else(|| {
            // Older instrument documents had no identity. Keep their library stable
            // across moves and presentation edits using the existing circuit identity.
            let mut hash = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128;
            let mut feed = |bytes: &[u8]| {
                for &byte in bytes {
                    hash = (hash ^ u128::from(byte))
                        .wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
                }
            };
            for node in self.nodes() {
                feed(node.title.as_bytes());
                feed(&[0xff]);
                feed(&[node.kind() as u8]);
            }
            feed(&[0xfe]);
            for cable in &self.graph.cables {
                for endpoint in [cable.source, cable.target] {
                    feed(&(endpoint.node as u64).to_le_bytes());
                    feed(&(endpoint.port as u64).to_le_bytes());
                }
            }
            uuid::Uuid::from_u128(hash)
        })
    }

    pub(super) fn node(&self, index: usize) -> NodeView<'_> {
        let view = &self.node_views[index];
        NodeView {
            title: &view.title,
            position: view.position,
            settings: self.graph.modules[index],
            appearance: &view.appearance,
        }
    }

    pub(super) fn module_color(&self, index: usize) -> Option<[u8; 3]> {
        self.node_views[index]
            .appearance
            .color
            .or(self.appearance.color)
    }

    pub(super) fn nodes(
        &self,
    ) -> impl DoubleEndedIterator<Item = NodeView<'_>> + ExactSizeIterator + '_ {
        (0..self.node_views.len()).map(|index| self.node(index))
    }

    pub(super) fn add_module(&mut self, kind: ModuleKind, position: Pos2) -> usize {
        let name = kind.display().title;
        let mut ordinal = 1;
        let mut title = name.to_owned();
        while self.nodes().any(|node| node.title == title) {
            ordinal += 1;
            title = format!("{name} {ordinal}");
        }
        let index = self.node_views.len();
        self.graph.modules.push(kind.defaults());
        self.node_views.push(NodePresentation {
            title,
            position,
            appearance: Appearance::default(),
        });
        if kind.has_controls()
            && let Some(panel) = &mut self.panel
        {
            panel.append(index);
        }
        self.selected = Some(Selection::node(index));
        index
    }

    pub(super) fn can_place(&self, kind: ModuleKind, position: Pos2) -> bool {
        let rect = Rect::from_min_size(position, kind.size());
        !self.nodes().any(|node| node.rect().intersects(rect))
    }

    pub(super) fn compatible_new(&self, origin: SocketId) -> impl Iterator<Item = NewPort> + '_ {
        let signal = self.port(origin).signal;
        ModuleKind::ALL.into_iter().flat_map(move |kind| {
            kind.ports(!origin.output)
                .iter()
                .enumerate()
                .filter_map(move |(index, port)| {
                    (port.signal == signal).then_some(NewPort { kind, index })
                })
        })
    }

    pub(super) fn add_connected(
        &mut self,
        origin: SocketId,
        choice: NewPort,
        at: Pos2,
        snap_to_grid: bool,
    ) -> Option<usize> {
        let output = !origin.output;
        let port = choice.kind.ports(output).get(choice.index)?;
        if port.signal != self.port(origin).signal {
            return None;
        }
        // Anchor the new port near the pointer, leaving space for the cable.
        let gap = if output { -42.0 } else { 42.0 };
        let mut position = snap_node(
            at - choice.kind.port_offset(output, choice.index) + egui::vec2(gap, 0.0),
            snap_to_grid,
        );
        let mut candidate = Rect::from_min_size(position, choice.kind.size());
        while let Some(overlap) = self.nodes().find(|node| node.rect().intersects(candidate)) {
            position.y = snap_node(
                egui::pos2(position.x, overlap.rect().bottom() + 32.0),
                snap_to_grid,
            )
            .y;
            candidate = Rect::from_min_size(position, choice.kind.size());
        }
        let node = self.add_module(choice.kind, position);
        self.connect(
            origin,
            SocketId {
                endpoint: Endpoint {
                    node,
                    port: choice.index,
                },
                output,
            },
        );
        Some(node)
    }

    pub(super) fn socket_ids(&self) -> impl Iterator<Item = SocketId> + '_ {
        self.nodes().enumerate().flat_map(|(node, module)| {
            [
                (false, module.kind().ports(false).len()),
                (true, module.kind().ports(true).len()),
            ]
            .into_iter()
            .flat_map(move |(output, count)| {
                (0..count).map(move |port| SocketId {
                    endpoint: Endpoint { node, port },
                    output,
                })
            })
        })
    }

    pub(super) fn port(&self, id: SocketId) -> &Port {
        &self.node(id.endpoint.node).kind().ports(id.output)[id.endpoint.port]
    }

    pub(super) fn socket_name(&self, id: SocketId) -> String {
        format!(
            "{} · {}",
            self.node(id.endpoint.node).label(),
            self.port(id).label
        )
    }

    pub(super) fn incoming(&self, target: Endpoint) -> Option<usize> {
        self.graph.incoming(target)
    }

    pub(super) fn connection(&self, source: Endpoint, target: Endpoint) -> Option<usize> {
        self.graph.connection(source, target)
    }

    pub(super) fn socket_color(&self, socket: SocketId) -> Color32 {
        if !socket.output && self.accepts_multiple(socket.endpoint) {
            theme::MOD_ROUTE
        } else {
            self.port(socket).signal.color()
        }
    }

    pub(super) fn accepts_multiple(&self, target: Endpoint) -> bool {
        self.node(target.node).kind().accepts_multiple(target.port)
    }

    pub(super) fn compatible(&self, first: SocketId, second: SocketId) -> bool {
        first.output != second.output
            && first.endpoint.node != second.endpoint.node
            && self.port(first).signal == self.port(second).signal
    }

    pub(super) fn connect(&mut self, first: SocketId, second: SocketId) {
        const DESCRIPTION: &str = "Select the cable to see its source and destination.";
        if !self.compatible(first, second) {
            return;
        }
        let (source, target) = if first.output {
            (first.endpoint, second.endpoint)
        } else {
            (second.endpoint, first.endpoint)
        };
        let (index, changed) = self.graph.connect(source, target);
        if changed {
            self.cable_notes
                .resize(self.graph.cables.len(), String::new());
            self.cable_notes[index] = DESCRIPTION.into();
        }
        self.selected = Some(Selection::Cable(index));
    }

    pub(super) fn remove(&mut self, target: EditTarget) {
        match target {
            EditTarget::Node(removed) => {
                self.node_views.remove(removed);
                if let Some(panel) = &mut self.panel {
                    panel.remove_node(removed);
                }
                for index in self.graph.remove_module(removed).into_iter().rev() {
                    self.cable_notes.remove(index);
                }
            }
            EditTarget::Cable(index) => {
                self.graph.cables.remove(index);
                self.cable_notes.remove(index);
            }
        }
        self.selected = None;
    }

    pub(super) fn selected_nodes(&self) -> &[usize] {
        match &self.selected {
            Some(Selection::Nodes(nodes)) => nodes,
            _ => &[],
        }
    }

    pub(super) fn select_in(&mut self, bounds: Rect) {
        let nodes: Vec<_> = self
            .nodes()
            .enumerate()
            .filter_map(|(index, node)| bounds.intersects(node.rect()).then_some(index))
            .collect();
        self.selected = (!nodes.is_empty()).then_some(Selection::Nodes(nodes));
    }

    pub(super) fn bounds(&self) -> Rect {
        if self.node_views.is_empty() {
            return Rect::from_center_size(Pos2::ZERO, egui::vec2(640.0, 360.0));
        }
        self.nodes()
            .fold(Rect::NOTHING, |bounds, node| bounds.union(node.rect()))
            .expand(36.0)
    }
}
