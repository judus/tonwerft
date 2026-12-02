//! Safe Rust side of the VST3 host adapter. CXX generates ownership-safe bindings.

use madsynth::{Instrument, InstrumentPlayer};
use std::sync::OnceLock;

const INSTRUMENT: &[u8] = include_bytes!("../../assets/Forge Bass.madinstrument");
const FILTER: usize = 4;
static DEFINITION: OnceLock<Result<Instrument, String>> = OnceLock::new();

#[allow(unsafe_code)] // Generated ABI shims. The Rust adapter uses safe APIs.
#[cxx::bridge(namespace = "madsynth")]
mod ffi {
    struct Stereo {
        left: f64,
        right: f64,
    }

    extern "Rust" {
        type BassRuntime;

        fn prepare_bass(rate: u32) -> Result<Box<BassRuntime>>;
        fn authored_cutoff() -> Result<f64>;
        fn set_cutoff(self: &mut BassRuntime, hz: f64) -> bool;
        fn note_on(self: &mut BassRuntime, note: u8, velocity: u8) -> bool;
        fn note_off(self: &mut BassRuntime, note: u8) -> bool;
        fn reset(self: &mut BassRuntime) -> bool;
        fn render(self: &mut BassRuntime) -> Stereo;
    }
}

fn definition() -> Result<&'static Instrument, String> {
    DEFINITION
        .get_or_init(|| Instrument::from_json(INSTRUMENT).map_err(|error| format!("{error:#}")))
        .as_ref()
        .map_err(Clone::clone)
}

fn authored_cutoff() -> Result<f64, String> {
    definition()?
        .filter_cutoff(FILTER)
        .ok_or_else(|| "Missing Forge Bass filter".into())
}

struct BassRuntime {
    player: InstrumentPlayer<'static>,
    cutoff: f64,
}

fn prepare_bass(rate: u32) -> Result<Box<BassRuntime>, String> {
    let player = definition()?
        .prepare(rate)
        .map_err(|error| format!("{error:#}"))?;
    Ok(Box::new(BassRuntime {
        player,
        cutoff: authored_cutoff()?,
    }))
}

impl BassRuntime {
    fn set_cutoff(&mut self, hz: f64) -> bool {
        if self.player.set_filter_cutoff(FILTER, hz).is_ok() {
            self.cutoff = hz;
            true
        } else {
            false
        }
    }

    fn note_on(&mut self, note: u8, velocity: u8) -> bool {
        self.player.note_on_with_velocity(note, velocity).is_ok()
    }

    fn note_off(&mut self, note: u8) -> bool {
        self.player.note_off(note).is_ok()
    }

    fn reset(&mut self) -> bool {
        self.player.stop().is_ok()
            && self.player.play_notes(&[], 0.0, 0.0).is_ok()
            && self.set_cutoff(self.cutoff)
    }

    fn render(&mut self) -> ffi::Stereo {
        let [left, right] = self.player.render_frame();
        ffi::Stereo { left, right }
    }
}

#[cfg(test)]
#[path = "../tests/render/mod.rs"]
mod tests;
