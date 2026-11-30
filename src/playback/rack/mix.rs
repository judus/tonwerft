//! Rack channel settings and click-free gain changes.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChannelMix {
    pub(crate) level: f64,
    pub(crate) balance: f64,
    pub(crate) muted: bool,
    pub(crate) solo: bool,
}

impl Default for ChannelMix {
    fn default() -> Self {
        Self {
            level: 1.0,
            balance: 0.0,
            muted: false,
            solo: false,
        }
    }
}

impl ChannelMix {
    pub(crate) fn validate(self) -> Result<(), &'static str> {
        validate_level(self.level)?;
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
        Self {
            current: [1.0; 2],
            target: [1.0; 2],
            frames_left: 0,
        }
    }
}

impl Gain {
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
