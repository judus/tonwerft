//! Port signatures for authored modules.

use super::{Port, Ports, Signal};
use Signal::{Audio, Control, Gate, Hertz, Note, Stereo, Sync};

const fn port(label: &'static str, signal: Signal) -> Port {
    Port { label, signal }
}

pub(super) const SEQUENCER: Ports = Ports {
    inputs: &[],
    outputs: &[
        const { port("Bass note", Note) },
        const { port("Bass gate", Gate) },
        const { port("Kick gate", Gate) },
    ],
};

pub(super) const NOTE_TO_PITCH: Ports = Ports {
    inputs: &[const { port("Note", Note) }],
    outputs: &[const { port("Pitch · Hz", Hertz) }],
};

pub(super) const GATE_PULSE: Ports = Ports {
    inputs: &[],
    outputs: &[const { port("Gate", Gate) }],
};

pub(super) const PITCH_SWEEP: Ports = Ports {
    inputs: &[const { port("Gate", Gate) }],
    outputs: &[const { port("Pitch · Hz", Hertz) }],
};

pub(super) const PERCUSSION: Ports = Ports {
    inputs: &[
        const { port("Trigger", Gate) },
        const { port("Pitch offset · st", Control) },
    ],
    outputs: &[
        const { port("Mono out", Audio) },
        const { port("Tune position", Control) },
    ],
};

pub(super) const NOISE: Ports = Ports {
    inputs: &[],
    outputs: &[const { port("Mono out", Audio) }],
};

pub(super) const FILTER: Ports = Ports {
    inputs: &[
        const { port("Mono in", Audio) },
        const { port("Cutoff mod · oct", Control) },
        const { port("Key tracking", Note) },
    ],
    outputs: &[const { port("Mono out", Audio) }],
};

pub(super) const LEVEL_PAN: Ports = Ports {
    inputs: &[
        const { port("Mono in", Audio) },
        const { port("Envelope", Control) },
        const { port("Gain mod", Control) },
    ],
    outputs: &[const { port("Stereo out", Stereo) }],
};

pub(super) const MONO_MIXER: Ports = Ports {
    inputs: &[
        const { port("Input 1", Audio) },
        const { port("Input 2", Audio) },
        const { port("Input 3", Audio) },
    ],
    outputs: &[const { port("Mono out", Audio) }],
};

pub(super) const MIXER: Ports = Ports {
    inputs: &[
        const { port("Layer 1", Stereo) },
        const { port("Layer 2", Stereo) },
        const { port("Layer 3", Stereo) },
    ],
    outputs: &[const { port("Stereo out", Stereo) }],
};

pub(super) const EFFECTS: Ports = Ports {
    inputs: &[
        const { port("Stereo in", Stereo) },
        const { port("Echo mix mod · %", Control) },
    ],
    outputs: &[const { port("Stereo out", Stereo) }],
};

pub(super) const STEREO_EFFECT: Ports = Ports {
    inputs: &[const { port("Stereo in", Stereo) }],
    outputs: &[const { port("Stereo out", Stereo) }],
};

pub(super) const MASTER: Ports = Ports {
    inputs: &[const { port("Stereo in", Stereo) }],
    outputs: &[],
};

pub(super) const CONTROL_MIXER: Ports = Ports {
    inputs: &[const { port("Control in · ×", Control) }],
    outputs: &[const { port("Sum", Control) }],
};

pub(super) const ROUTING_SWITCH: Ports = Ports {
    inputs: &[const { port("Control in", Control) }],
    outputs: &[
        const { port("Out A", Control) },
        const { port("Out B", Control) },
        const { port("Out C", Control) },
    ],
};

pub(super) const OSCILLATOR: Ports = Ports {
    inputs: &[
        const { port("Pitch · Hz", Hertz) },
        const { port("Phase · rad", Control) },
        const { port("Pitch offset · st", Control) },
        const { port("Pulse width · pp", Control) },
        const { port("Sync in", Sync) },
    ],
    outputs: &[
        const { port("Audio", Audio) },
        const { port("Cycle out", Sync) },
        const { port("Mod out", Control) },
    ],
};
