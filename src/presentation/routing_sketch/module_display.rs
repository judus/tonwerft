//! Labels and descriptions for the desktop module cards.

use crate::instrument::ModuleKind;

pub(super) struct ModuleDisplay {
    pub(super) title: &'static str,
    pub(super) category: &'static str,
    pub(super) description: &'static str,
    pub(super) fields: &'static [(&'static str, &'static str)],
}

impl ModuleKind {
    pub(super) const fn display(self) -> ModuleDisplay {
        match self {
            Self::Keyboard => ModuleDisplay {
                title: "Keyboard",
                category: "INPUT",
                description: "Outputs note and gate signals plus two assignable MIDI controllers. Pitch Bend is centered at zero (−1…+1). Mod Wheel sends its held position (0…1) on CC 1.",
                fields: &[("Note range", "C3 – C5")],
            },
            Self::Sequencer => SEQUENCER,
            Self::NoteToPitch => NOTE_TO_PITCH,
            Self::Mapping => ModuleDisplay {
                title: "Mapping",
                category: "UTILITY",
                description: "Maps keyboard note values to a frequency range.",
                fields: &[
                    ("Input", "48 … 72"),
                    ("Output", "0.2 … 12 Hz"),
                    ("Curve", "Logarithmic"),
                ],
            },
            Self::Envelope => ModuleDisplay {
                title: "Envelope",
                category: "MODULATION",
                description: "A gate triggers a control envelope. Its output can modulate a parameter such as LFO depth.",
                fields: &[],
            },
            Self::Lfo => ModuleDisplay {
                title: "LFO",
                category: "MODULATION",
                description: "A slow oscillator with separate rate and depth inputs.",
                fields: &[],
            },
            Self::ControlMixer => ModuleDisplay {
                title: "Control mixer",
                category: "MODULATION",
                description: "Adds control signals together. Each input cable can scale or invert its signal.",
                fields: &[],
            },
            Self::RoutingSwitch => ModuleDisplay {
                title: "Routing switch",
                category: "MODULATION",
                description: "Send one control signal to three independently switched outputs.",
                fields: &[],
            },
            Self::Oscillator => OSCILLATOR,
            Self::GatePulse => GATE_PULSE,
            Self::PitchSweep => PITCH_SWEEP,
            Self::Percussion => ModuleDisplay {
                title: "Percussion source",
                category: "AUDIO",
                description: "Triggered dual oscillators and noise, with selectable FM, mixing and pitch sweeps.",
                fields: &[],
            },
            Self::Noise => NOISE,
            Self::Filter => FILTER,
            Self::LevelPan => LEVEL_PAN,
            Self::MonoMixer => MONO_MIXER,
            Self::Mixer => MIXER,
            Self::Effects => EFFECTS,
            Self::Delay => ModuleDisplay {
                title: "Stereo Delay",
                category: "EFFECT",
                description: "Stereo repeats with feedback, damping and dry/wet mix.",
                fields: &[],
            },
            Self::Reverb => ModuleDisplay {
                title: "Stereo Reverb",
                category: "EFFECT",
                description: "Stereo room ambience with decay, pre-delay, damping and dry/wet mix.",
                fields: &[],
            },
            Self::Chorus => ModuleDisplay {
                title: "Stereo Chorus",
                category: "EFFECT",
                description: "Stereo modulation with rate, depth, spread and dry/wet mix.",
                fields: &[],
            },
            Self::Compressor => ModuleDisplay {
                title: "Stereo Compressor",
                category: "EFFECT",
                description: "Stereo-linked peak compression with attack, release and gain reduction.",
                fields: &[],
            },
            Self::Master => MASTER,
        }
    }
}

const SEQUENCER: ModuleDisplay = ModuleDisplay {
    title: "Step sequencer",
    category: "TIMING",
    description: "Loops 16 sixteenth notes. The bass row sends note and gate, and the kick row has its own gate.",
    fields: &[("Pattern", "16 steps")],
};

const NOTE_TO_PITCH: ModuleDisplay = ModuleDisplay {
    title: "Note to pitch",
    category: "TUNING",
    description: "Maps notes to pitch at A4 = 440 Hz. Glide sets portamento between held notes.",
    fields: &[],
};

const GATE_PULSE: ModuleDisplay = ModuleDisplay {
    title: "Audition gate",
    category: "TIMING",
    description: "A timed gate for auditioning a one-shot sound. Starts the envelopes and pitch sweeps together.",
    fields: &[("Mode", "One-shot"), ("Body", "0.5 s")],
};

const PITCH_SWEEP: ModuleDisplay = ModuleDisplay {
    title: "Pitch sweep",
    category: "CONTROL",
    description: "Starts an exponential frequency sweep on a gate. An oscillator can also take a separate musical pitch offset.",
    fields: &[],
};

const NOISE: ModuleDisplay = ModuleDisplay {
    title: "Noise",
    category: "SOUND SOURCE",
    description: "A seeded noise source for the transient layer.",
    fields: &[("Source", "White noise")],
};

const FILTER: ModuleDisplay = ModuleDisplay {
    title: "Filter",
    category: "FILTER",
    description: "Sweeps from low-pass through notch to high-pass, or selects band-pass. Cutoff modulation is measured in octaves.",
    fields: &[],
};

const LEVEL_PAN: ModuleDisplay = ModuleDisplay {
    title: "Level / pan",
    category: "LAYER OUTPUT",
    description: "Applies the amplitude envelope and level, then pans the voice into stereo.",
    fields: &[],
};

const MONO_MIXER: ModuleDisplay = ModuleDisplay {
    title: "Mono mixer",
    category: "SUM",
    description: "Mixes three mono signals at independent input levels.",
    fields: &[],
};

const MIXER: ModuleDisplay = ModuleDisplay {
    title: "Stereo mixer",
    category: "SUM",
    description: "Sums the three stereo layer outputs.",
    fields: &[("Inputs", "3 stereo buses")],
};

const EFFECTS: ModuleDisplay = ModuleDisplay {
    title: "Shared effects",
    category: "STEREO FX",
    description: "Drive, bit crush, echo and room share one stereo path. Echo Mix accepts several modulation sources, each with its own signed depth.",
    fields: &[("Order", "Drive → Crush"), ("", "Echo → Room")],
};

const MASTER: ModuleDisplay = ModuleDisplay {
    title: "Master output",
    category: "OUTPUT",
    description: "The stereo output at the end of the patch.",
    fields: &[("Channels", "Left / right")],
};

const OSCILLATOR: ModuleDisplay = ModuleDisplay {
    title: "Oscillator",
    category: "SOUND SOURCE",
    description: "An audio oscillator with sine, saw and variable-width pulse waves. Cycle out pulses on a completed cycle. Sync in resets phase to zero.",
    fields: &[],
};
