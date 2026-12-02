//! `MadSynth` instrument preparation and playback.

#[cfg(feature = "desktop")]
mod app;
mod application;
#[cfg(feature = "desktop")]
mod audio;
#[cfg(feature = "desktop")]
mod desktop;
mod effects;
mod envelope;
mod filter;
mod generator;
mod headless;
mod instrument;
mod lfo;
#[cfg(all(feature = "desktop", target_os = "linux"))]
mod midi;
mod noise;
mod oscillator;
mod percussion;
mod performance;
mod pitch_sweep;
mod playback;
#[cfg(feature = "desktop")]
mod presentation;
#[cfg(feature = "desktop")]
mod rack_export;
mod sequencer;
mod voice_graph;

#[cfg(feature = "desktop")]
pub use desktop::run_desktop;
pub use headless::{Instrument, InstrumentPlayer};
