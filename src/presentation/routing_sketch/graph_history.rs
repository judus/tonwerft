//! Undo history for authored graph and faceplate edits within one editor draft.

use std::collections::VecDeque;

use super::model::Diagram;

const LIMIT: usize = 64;

#[derive(Default)]
pub(super) struct History {
    past: VecDeque<Diagram>,
    future: Vec<Diagram>,
    gesture: Option<Diagram>,
}

impl History {
    pub(super) fn record(&mut self, before: Diagram, after: &Diagram, dragging: bool) {
        if dragging {
            if self.gesture.is_none() && different(&before, after) {
                self.gesture = Some(before);
            }
        } else {
            let before = self.gesture.take().unwrap_or(before);
            if different(&before, after) {
                self.push(before);
            }
        }
    }

    fn push(&mut self, before: Diagram) {
        self.future.clear();
        if self.past.len() == LIMIT {
            self.past.pop_front();
        }
        self.past.push_back(before);
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.past.is_empty() || self.gesture.is_some()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.future.is_empty() && self.gesture.is_none()
    }

    pub(super) fn undo(&mut self, current: &mut Diagram) -> bool {
        if let Some(before) = self.gesture.take()
            && different(&before, current)
        {
            self.push(before);
        }
        let Some(before) = self.past.pop_back() else {
            return false;
        };
        self.future.push(restore(current, before));
        true
    }

    pub(super) fn redo(&mut self, current: &mut Diagram) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let Some(after) = self.future.pop() else {
            return false;
        };
        self.past.push_back(restore(current, after));
        true
    }
}

fn different(left: &Diagram, right: &Diagram) -> bool {
    left.graph.modules != right.graph.modules
        || left.graph.cables != right.graph.cables
        || left.node_views != right.node_views
        || left.cable_notes != right.cable_notes
        || left.appearance != right.appearance
        || left.panel != right.panel
}

fn restore(current: &mut Diagram, mut restored: Diagram) -> Diagram {
    restored.graph.voices = current.graph.voices;
    restored.graph.keyboard = current.graph.keyboard;
    restored.selected = None;
    std::mem::replace(current, restored)
}

#[cfg(test)]
mod tests {
    use super::{History, different};
    use crate::presentation::routing_sketch::{examples, model::EditTarget};
    use eframe::egui::vec2;

    #[test]
    fn a_drag_is_one_step_and_deleting_a_node_restores_its_cables_on_undo() {
        let mut graph = examples::starter();
        let start = graph.clone();
        let mut history = History::default();
        for _ in 0..8 {
            let before = graph.clone();
            graph.node_views[2].position += vec2(8.0, 0.0);
            history.record(before, &graph, true);
        }
        history.record(graph.clone(), &graph, false);
        let moved = graph.clone();
        graph.remove(EditTarget::Node(2));
        history.record(moved.clone(), &graph, false);
        assert!(graph.graph.cables.len() < moved.graph.cables.len());
        assert!(history.undo(&mut graph));
        assert!(!different(&graph, &moved));
        assert!(history.undo(&mut graph));
        assert!(!different(&graph, &start));
        assert!(!history.undo(&mut graph));
        assert!(history.redo(&mut graph));
        assert!(!different(&graph, &moved));
        graph.appearance.label = Some("New branch".into());
        history.record(moved, &graph, false);
        assert!(!history.redo(&mut graph));
    }
}
