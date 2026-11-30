//! Host-independent values supplied to an instrument's performance inputs.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Wheels {
    pub(crate) bend: f32,
    pub(crate) modulation: f32,
}

impl Wheels {
    pub(crate) fn offset(self, depths: Self) -> f64 {
        f64::from(self.bend).mul_add(
            f64::from(depths.bend),
            f64::from(self.modulation) * f64::from(depths.modulation),
        )
    }
}

/// Temporary input values replace the corresponding on-screen controls.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct WheelOverrides {
    pub(crate) bend: Option<f32>,
    pub(crate) modulation: Option<f32>,
}

impl WheelOverrides {
    pub(crate) fn resolve(self, base: Wheels) -> Wheels {
        Wheels {
            bend: self.bend.unwrap_or(base.bend),
            modulation: self.modulation.unwrap_or(base.modulation),
        }
    }
}

#[cfg(all(feature = "desktop", target_os = "linux"))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MidiEvent {
    Note(crate::playback::Edge),
    Bend(f32),
    Modulation(f32),
    Sustain(bool),
    ReleaseNotes,
    Disconnect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Velocity(u8);

impl Default for Velocity {
    fn default() -> Self {
        Self(127)
    }
}

impl Velocity {
    #[cfg(all(feature = "desktop", target_os = "linux"))]
    pub(crate) fn from_midi(value: u8) -> Option<Self> {
        (1..=127).contains(&value).then_some(Self(value))
    }

    pub(crate) fn gain(self) -> f64 {
        f64::from(self.0) / 127.0
    }
}
