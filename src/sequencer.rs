//! Editable pattern and sample-clocked sixteenth-note transport.

#[cfg(feature = "desktop")]
pub(crate) mod arrangement;

pub(crate) const STEPS: usize = 16;
pub(crate) const MIN_BPM: u16 = 40;
pub(crate) const MAX_BPM: u16 = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NoteStep {
    pub(crate) note: u8,
    pub(crate) enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pattern {
    pub(crate) bpm: u16,
    pub(crate) bass: [NoteStep; STEPS],
    pub(crate) kick: [bool; STEPS],
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            bpm: 120,
            bass: [NoteStep {
                note: 36,
                enabled: false,
            }; STEPS],
            kick: [false; STEPS],
        }
    }
}

impl Pattern {
    pub(crate) fn validate(self) -> Result<(), &'static str> {
        if !(MIN_BPM..=MAX_BPM).contains(&self.bpm) {
            return Err("Tempo must be between 40 and 240 BPM");
        }
        if self.bass.iter().any(|step| step.note > 127) {
            return Err("Bass notes must be between 0 and 127");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Position {
    pub(crate) step: u8,
    pub(crate) gate: bool,
}

/// Integer timing keeps the fractional part between steps at every tempo.
pub(crate) struct Clock {
    phase: u32,
    units_per_step: u32,
    step: u8,
}

impl Clock {
    pub(crate) fn new(sample_rate: u32) -> Self {
        Self {
            phase: 0,
            units_per_step: sample_rate * 60,
            step: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.phase = 0;
        self.step = 0;
    }

    pub(crate) fn next(&mut self, bpm: u16) -> Position {
        let position = Position {
            step: self.step,
            gate: self.phase < self.units_per_step * 3 / 4,
        };
        self.phase += u32::from(bpm) * 4;
        if self.phase >= self.units_per_step {
            self.phase -= self.units_per_step;
            self.step += 1;
            if usize::from(self.step) == STEPS {
                self.step = 0;
            }
        }
        position
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, STEPS};

    #[test]
    fn fractional_step_lengths_do_not_accumulate_drift() {
        let mut clock = Clock::new(48_000);
        for frame in 0_u32..400_000 {
            let position = clock.next(123);
            let ticks = frame * 123 * 4;
            assert_eq!(
                usize::from(position.step),
                (ticks / 2_880_000) as usize % STEPS
            );
            assert_eq!(position.gate, ticks % 2_880_000 < 2_160_000);
        }
        clock.reset();
        assert_eq!(clock.next(120).step, 0);
    }
}
