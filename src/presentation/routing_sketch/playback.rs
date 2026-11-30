//! Per-device controls and a cache of the instrument's prepared musical graph.

use eframe::egui::{self, RichText};

use super::{model::Diagram, performance_panel, sequence_panel};
use crate::{
    application::PlaybackRequest,
    instrument::{InstrumentGraph, ModuleSettings, Prepared},
    performance::Wheels,
    presentation::{
        keyboard::KeysView,
        theme::{self, DeviceTheme},
    },
};

#[derive(Default)]
pub(super) struct Performance {
    preparation: Option<(InstrumentGraph, Prepared)>,
    wheels: Wheels,
    playing: bool,
}

impl Performance {
    pub(super) fn prepared(&mut self, graph: &InstrumentGraph) -> &Prepared {
        if self
            .preparation
            .as_ref()
            .is_none_or(|(source, _)| source != graph)
        {
            self.preparation = Some((graph.clone(), graph.prepare()));
        }
        let Some((_, prepared)) = &self.preparation else {
            unreachable!("Instrument preparation was initialized");
        };
        prepared
    }

    pub(super) fn has_audio_output(
        &mut self,
        graph: &InstrumentGraph,
        routes: [Option<usize>; 2],
    ) -> bool {
        match self.prepared(graph) {
            Prepared::Keyboard(_) => true,
            Prepared::Sequence {
                jam: Ok(program), ..
            } => program.has_local_output(routes),
            _ => false,
        }
    }

    pub(super) fn show_keyboard(
        &mut self,
        ui: &mut egui::Ui,
        graph: &mut InstrumentGraph,
        deck: Option<(&DeviceTheme, &str)>,
        held: &[u8],
    ) -> KeysView {
        let stacked =
            matches!(self.prepared(graph), Prepared::Keyboard(program) if program.has_two_layers());
        performance_panel::show(
            ui,
            deck,
            &mut graph.voices,
            &mut self.wheels,
            &mut graph.keyboard,
            stacked,
            held,
        )
    }

    pub(super) fn show_sequence(
        &mut self,
        ui: &mut egui::Ui,
        graph: &mut InstrumentGraph,
        playhead: Option<u8>,
    ) {
        let Prepared::Sequence { index, jam } = self.prepared(graph) else {
            return;
        };
        let index = *index;
        let playable = jam.is_ok();
        let error = jam.as_ref().err().copied();
        let ModuleSettings::Sequencer(pattern) = &mut graph.modules[index] else {
            unreachable!("A sequencer program references its pattern module");
        };
        self.playing &= playable && ui.is_enabled();
        sequence_panel::show(ui, pattern, &mut self.playing, playable, playhead);
        if let Some(error) = error {
            ui.label(RichText::new(error).small().color(theme::MUTED));
        }
        ui.add_enabled_ui(playable, |ui| {
            performance_panel::wheel_controls(ui, &mut self.wheels, false);
        });
    }

    pub(super) fn stop(&mut self) {
        self.playing = false;
    }

    pub(super) fn request(&mut self, diagram: &Diagram) -> Option<PlaybackRequest> {
        let graph = &diagram.graph;
        let wheels = self.wheels;
        let playing = self.playing;
        match self.prepared(graph) {
            Prepared::Keyboard(program) => program
                .live_request(&[], None, graph.voices, graph.keyboard, wheels)
                .ok(),
            Prepared::Sequence {
                index,
                jam: Ok(program),
            } => {
                let ModuleSettings::Sequencer(pattern) = graph.modules[*index] else {
                    unreachable!("A sequencer program references its pattern module");
                };
                program
                    .request(pattern, playing, wheels)
                    .map(PlaybackRequest::Sequence)
                    .ok()
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
