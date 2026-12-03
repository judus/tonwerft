//! Rack channel settings and click-free gain changes.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use super::effects::Id;

#[derive(Clone)]
pub(crate) struct MeterTap<const CHANNELS: usize = 2>(Arc<[AtomicU64; CHANNELS]>);

impl<const CHANNELS: usize> Default for MeterTap<CHANNELS> {
    fn default() -> Self {
        Self(Arc::new(std::array::from_fn(|_| AtomicU64::default())))
    }
}

impl<const CHANNELS: usize> MeterTap<CHANNELS> {
    pub(super) fn publish(&self, peaks: [f64; CHANNELS]) {
        for (target, peak) in self.0.iter().zip(peaks) {
            target.fetch_max(peak.to_bits(), Ordering::Relaxed);
        }
    }

    pub(crate) fn take(&self) -> [f64; CHANNELS] {
        self.0
            .each_ref()
            .map(|peak| f64::from_bits(peak.swap(0, Ordering::Relaxed)))
    }
}

#[derive(Default)]
pub(crate) struct Meters {
    pub(crate) channels: BTreeMap<usize, [f64; 2]>,
    pub(crate) master: [f64; 2],
    pub(crate) aux: [f64; 2],
    pub(crate) effect_reduction: BTreeMap<Id, f64>,
}

impl Meters {
    /// Peak applied attenuation as a fraction of unity gain.
    pub(crate) fn gain_reduction(&self, id: Id) -> f64 {
        self.effect_reduction.get(&id).copied().unwrap_or_default()
    }
}

pub(super) fn observe(peaks: &mut [f64; 2], frame: [f64; 2]) {
    for (peak, value) in peaks.iter_mut().zip(frame) {
        *peak = peak.max(value.abs());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChannelMix {
    pub(crate) level: f64,
    pub(crate) balance: f64,
    pub(crate) muted: bool,
    pub(crate) solo: bool,
    #[serde(default)]
    pub(crate) send: f64,
}

impl Default for ChannelMix {
    fn default() -> Self {
        Self {
            level: 1.0,
            balance: 0.0,
            muted: false,
            solo: false,
            send: 0.0,
        }
    }
}

impl ChannelMix {
    pub(crate) fn validate(self) -> Result<(), &'static str> {
        validate_level(self.level)?;
        validate_level(self.send).map_err(|_| "Send level must be between 0 and 1")?;
        if !(-1.0..=1.0).contains(&self.balance) {
            return Err("Balance must be between -1 and 1");
        }
        Ok(())
    }

    pub(super) fn gains(self, included: bool) -> [f64; 2] {
        if !included || self.muted {
            return [0.0; 2];
        }
        [
            self.level * (1.0 - self.balance.max(0.0)),
            self.level * (1.0 + self.balance.min(0.0)),
        ]
    }
}

pub(crate) fn validate_level(level: f64) -> Result<(), &'static str> {
    if !(0.0..=1.0).contains(&level) {
        return Err("Level must be between 0 and 1");
    }
    Ok(())
}

pub(super) struct Gain {
    current: [f64; 2],
    target: [f64; 2],
    frames_left: u32,
}

impl Default for Gain {
    fn default() -> Self {
        Self::at(1.0)
    }
}

impl Gain {
    pub(super) fn at(level: f64) -> Self {
        Self {
            current: [level; 2],
            target: [level; 2],
            frames_left: 0,
        }
    }

    pub(super) fn retarget(&mut self, target: [f64; 2], frames: u32) {
        if self.target.map(f64::to_bits) != target.map(f64::to_bits) {
            self.target = target;
            self.frames_left = frames;
        }
    }

    pub(super) fn apply(&mut self, [left, right]: [f64; 2]) -> [f64; 2] {
        match self.frames_left {
            0 => {}
            1 => self.current = self.target,
            remaining => {
                for (gain, target) in self.current.iter_mut().zip(self.target) {
                    *gain += (target - *gain) / f64::from(remaining);
                }
            }
        }
        self.frames_left = self.frames_left.saturating_sub(1);
        [left * self.current[0], right * self.current[1]]
    }
}
