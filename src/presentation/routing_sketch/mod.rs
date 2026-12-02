//! Instrument authoring, faceplates and rack presentation.

mod cable_control;
mod canvas;
mod canvas_geometry;
mod connections;
mod document;
mod editor;
mod editor_inspector;
mod effect_panel;
mod envelope_panel;
mod examples;
mod filter_panel;
mod graph_history;
mod instrument_file;
mod instrument_view;
mod lfo_panel;
mod model;
mod module_controls;
mod module_display;
mod oscillator_panel;
mod panel_layout;
mod percussion_panel;
mod performance_panel;
mod playback;
mod rack;
mod rack_panel;
mod routing_switch_panel;
mod sequence_panel;
mod sound_lab;
mod utility_panels;
mod waveform;

pub(super) use rack::Rack;
