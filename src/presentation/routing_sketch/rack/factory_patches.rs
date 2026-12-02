//! Read-only factory patches bundled from the application assets.

use super::patch_file::PatchFile;
use anyhow::Result;

pub(super) struct FactoryPatch {
    pub(super) key: &'static str,
    pub(super) name: &'static str,
    bytes: &'static [u8],
}

impl FactoryPatch {
    pub(super) fn read(&self) -> Result<PatchFile> {
        PatchFile::bundled(self.bytes)
    }
}

pub(super) const CATALOGUE: &[FactoryPatch] = &[
    FactoryPatch {
        key: "2-xm-warm-pad",
        name: "Warm Pad",
        bytes: include_bytes!("../../../../assets/factory-patches/2-xm-warm-pad.twp"),
    },
    FactoryPatch {
        key: "pro-800-soft-brass",
        name: "Soft Brass",
        bytes: include_bytes!("../../../../assets/factory-patches/pro-800-soft-brass.twp"),
    },
    FactoryPatch {
        key: "syncussion-deep-kick",
        name: "Deep Kick",
        bytes: include_bytes!("../../../../assets/factory-patches/syncussion-deep-kick.twp"),
    },
    FactoryPatch {
        key: "2-xm-glass-pluck",
        name: "Glass Pluck",
        bytes: include_bytes!("../../../../assets/factory-patches/2-xm-glass-pluck.twp"),
    },
    FactoryPatch {
        key: "2-xm-pulse-bass",
        name: "Pulse Bass",
        bytes: include_bytes!("../../../../assets/factory-patches/2-xm-pulse-bass.twp"),
    },
    FactoryPatch {
        key: "pro-800-round-bass",
        name: "Round Bass",
        bytes: include_bytes!("../../../../assets/factory-patches/pro-800-round-bass.twp"),
    },
    FactoryPatch {
        key: "pro-800-pwm-strings",
        name: "PWM Strings",
        bytes: include_bytes!("../../../../assets/factory-patches/pro-800-pwm-strings.twp"),
    },
    FactoryPatch {
        key: "syncussion-tight-kit",
        name: "Tight Kit",
        bytes: include_bytes!("../../../../assets/factory-patches/syncussion-tight-kit.twp"),
    },
    FactoryPatch {
        key: "syncussion-metal-percussion",
        name: "Metal Percussion",
        bytes: include_bytes!("../../../../assets/factory-patches/syncussion-metal-percussion.twp"),
    },
];
