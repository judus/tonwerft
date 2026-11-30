//! Device selection and rack-level MIDI routing contracts.

use crate::instrument::controls::Parameter;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PortId(pub(crate) i32, pub(crate) i32);

#[cfg(target_os = "linux")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Port {
    pub(crate) id: PortId,
    pub(crate) name: String,
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) port: Option<PortId>,
    /// Zero-based MIDI channel. The desktop displays channels 1 through 16.
    pub(crate) channel: u8,
}

#[cfg(target_os = "linux")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Status {
    pub(crate) ports: Vec<Port>,
    pub(crate) selection: Selection,
    pub(crate) error: Option<String>,
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ControlChange {
    pub(crate) number: u8,
    pub(crate) value: u8,
    pub(crate) presses: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ControlTarget {
    pub(crate) device: usize,
    pub(crate) module: String,
    pub(crate) parameter: Parameter,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Binding {
    pub(crate) cc: u8,
    pub(crate) target: ControlTarget,
}

/// A missing destination follows selection. Saved IDs are indexes in the rack document.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Routing {
    pub(crate) destination: Option<usize>,
    pub(crate) bindings: Vec<Binding>,
}

impl Routing {
    pub(crate) fn is_empty(&self) -> bool {
        self.destination.is_none() && self.bindings.is_empty()
    }

    pub(crate) fn remap(&self, map: impl Fn(usize) -> Option<usize>) -> Result<Self> {
        let remap = |id| map(id).context("MIDI route points to a missing rack instrument");
        let destination = self.destination.map(remap).transpose()?;
        let bindings = self
            .bindings
            .iter()
            .map(|binding| {
                let mut binding = binding.clone();
                binding.target.device = remap(binding.target.device)?;
                Ok(binding)
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            destination,
            bindings,
        })
    }

    pub(crate) fn validate(&self, valid: impl Fn(&ControlTarget) -> bool) -> Result<()> {
        let mut controls = HashSet::new();
        let mut targets = HashSet::new();
        for binding in &self.bindings {
            ensure!(
                learnable(binding.cc),
                "MIDI CC {} is reserved or out of range",
                binding.cc
            );
            ensure!(
                controls.insert(binding.cc),
                "Duplicate MIDI CC {}",
                binding.cc
            );
            ensure!(
                targets.insert(&binding.target),
                "A parameter has multiple MIDI bindings"
            );
            ensure!(
                valid(&binding.target),
                "MIDI CC {} points to a missing module parameter",
                binding.cc
            );
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn bind(&mut self, cc: u8, target: ControlTarget) {
        self.bindings
            .retain(|binding| binding.cc != cc && binding.target != target);
        self.bindings.push(Binding { cc, target });
    }

    pub(crate) fn remove_device(&mut self, device: usize) {
        if self.destination == Some(device) {
            self.destination = None;
        }
        self.bindings
            .retain(|binding| binding.target.device != device);
    }
}

pub(crate) const fn learnable(cc: u8) -> bool {
    cc < 120 && !matches!(cc, 1 | 64)
}
