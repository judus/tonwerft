//! The versioned instrument file and its projection onto musical state.

use super::{Connection, Endpoint, InstrumentGraph, ModuleSettings};
use crate::playback::{KeyboardLayout, VoiceCount};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(crate) const FORMAT: &str = "tonwerft.instrument";
pub(crate) const VERSION: u32 = 16;
const UNIDENTIFIED_VERSION: u32 = 15;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct InstrumentFile {
    pub(crate) format: String,
    pub(crate) version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) id: Option<uuid::Uuid>,
    pub(crate) voices: u8,
    pub(crate) keyboard: KeyboardLayout,
    pub(crate) modules: Vec<ModuleRecord>,
    pub(crate) cables: Vec<CableRecord>,
    pub(crate) panel: Option<PanelLayout>,
    #[serde(default, skip_serializing_if = "Appearance::is_default")]
    pub(crate) appearance: Appearance,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModuleRecord {
    pub(crate) title: String,
    pub(crate) position: [f32; 2],
    pub(crate) preview: ModuleSettings,
    #[serde(default, skip_serializing_if = "Appearance::is_default")]
    pub(crate) appearance: Appearance,
}

/// Curated surface finish stored with an instrument or module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Finish {
    #[default]
    FlightDeck,
    FieldUnit,
    LabTerminal,
}

/// Presentation overrides. Missing values inherit the parent surface.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Appearance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) color: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) finish: Option<Finish>,
}

impl Appearance {
    const fn is_default(&self) -> bool {
        self.label.is_none() && self.color.is_none() && self.finish.is_none()
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn label_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.label
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .unwrap_or(fallback)
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn validate(&self) -> Result<()> {
        if let Some(label) = &self.label {
            ensure!(
                !label.trim().is_empty() && !label.chars().any(char::is_control),
                "A custom label must contain text and fit on one line"
            );
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CableRecord {
    pub(crate) source: Endpoint,
    pub(crate) target: Endpoint,
    pub(crate) amount: Option<f32>,
    pub(crate) description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PanelLayout {
    pub(crate) sections: Vec<PanelSection>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PanelSection {
    pub(crate) title: String,
    pub(crate) modules: Vec<usize>,
}

impl InstrumentFile {
    pub(crate) fn graph(&self) -> Result<InstrumentGraph> {
        let voices = self.validate_graph()?;
        let modules = self
            .modules
            .iter()
            .map(|module| module.preview)
            .collect::<Vec<_>>();
        let cables = self
            .cables
            .iter()
            .map(|cable| {
                let amount = modules[cable.target.node]
                    .kind()
                    .initial_amount(cable.target.port)
                    .zip(cable.amount)
                    .map(|(mut amount, value)| {
                        amount.value = value;
                        amount
                    });
                Connection {
                    source: cable.source,
                    target: cable.target,
                    amount,
                }
            })
            .collect();
        Ok(InstrumentGraph {
            voices,
            keyboard: self.keyboard,
            modules,
            cables,
        })
    }

    fn validate_graph(&self) -> Result<VoiceCount> {
        ensure!(self.format == FORMAT, "Invalid Tonwerft instrument format");
        ensure!(
            (self.version == VERSION && self.id.is_some_and(|id| !id.is_nil()))
                || (self.version == UNIDENTIFIED_VERSION && self.id.is_none()),
            "Unsupported instrument version {} (expected {VERSION})",
            self.version
        );
        let voices = VoiceCount::new(self.voices).map_err(anyhow::Error::msg)?;
        self.keyboard.validate().map_err(anyhow::Error::msg)?;
        for (index, module) in self.modules.iter().enumerate() {
            validate_settings(module.preview)
                .with_context(|| format!("Invalid settings for module {}", index + 1))?;
        }
        let mut targets = HashSet::new();
        let mut connections = HashSet::new();
        for (index, cable) in self.cables.iter().enumerate() {
            self.validate_cable(cable, &mut targets, &mut connections)
                .with_context(|| format!("Invalid cable {}", index + 1))?;
        }
        Ok(voices)
    }

    fn validate_cable(
        &self,
        cable: &CableRecord,
        targets: &mut HashSet<Endpoint>,
        connections: &mut HashSet<(Endpoint, Endpoint)>,
    ) -> Result<()> {
        let source = self
            .modules
            .get(cable.source.node)
            .context("Source module is missing")?;
        let target = self
            .modules
            .get(cable.target.node)
            .context("Destination module is missing")?;
        let output = source
            .preview
            .kind()
            .ports(true)
            .get(cable.source.port)
            .context("Source port is missing")?;
        let input = target
            .preview
            .kind()
            .ports(false)
            .get(cable.target.port)
            .context("Destination port is missing")?;
        ensure!(
            cable.source.node != cable.target.node,
            "A module cannot connect to itself"
        );
        ensure!(
            output.signal == input.signal,
            "Incompatible ports {} and {}",
            output.label,
            input.label
        );
        ensure!(
            connections.insert((cable.source, cable.target)),
            "Duplicate connection"
        );
        ensure!(
            target.preview.kind().accepts_multiple(cable.target.port)
                || targets.insert(cable.target),
            "The same input has multiple connections"
        );
        validate_amount(
            target
                .preview
                .kind()
                .initial_amount(cable.target.port)
                .as_ref(),
            cable.amount,
        )
    }
}

pub(super) fn validate_amount(schema: Option<&super::Amount>, value: Option<f32>) -> Result<()> {
    match (schema, value) {
        (Some(schema), Some(value)) => {
            ensure!(
                (-schema.maximum..=schema.maximum).contains(&value),
                "Connection amount out of range"
            );
        }
        (None, None) => {}
        _ => anyhow::bail!("Unexpected or missing connection amount"),
    }
    Ok(())
}

pub(super) fn validate_settings(preview: ModuleSettings) -> Result<()> {
    // The sketch stores knob positions in 0–1; the graph owns the unit conversions.
    let controls: &[f32] = match &preview {
        ModuleSettings::Envelope(value) => {
            &[value.attack, value.decay, value.sustain, value.release]
        }
        ModuleSettings::Lfo(value) => &[value.rate, value.phase, value.depth],
        ModuleSettings::Oscillator(value) => {
            ensure!(
                crate::oscillator::TRANSPOSE_RANGE.contains(&value.transpose),
                "Oscillator transpose outside ±30 semitones"
            );
            ensure!(
                (-50.0..=50.0).contains(&value.detune),
                "Fine tuning outside ±50 cents"
            );
            crate::oscillator::PulseWidth::new(value.pulse_width).map_err(anyhow::Error::msg)?;
            &[value.pitch, value.phase, value.level, value.pulse_mix]
        }
        ModuleSettings::MonoMixer(gains) => gains,
        ModuleSettings::LevelPan { level, pan } => &[*level, *pan],
        ModuleSettings::NoteToPitch(tuning) => {
            ensure!(
                (0.0..=crate::oscillator::MAX_GLIDE_MS).contains(&tuning.glide_ms),
                "Glide outside 0–2000 ms"
            );
            ensure!(
                (-100.0..=100.0).contains(&tuning.cents),
                "Master tune outside ±100 cents"
            );
            &[]
        }
        ModuleSettings::StereoEffect(settings) => {
            return settings.validate().map(|_| ()).map_err(anyhow::Error::msg);
        }
        ModuleSettings::Filter(value) => &[value.cutoff, value.resonance, value.low_high],
        ModuleSettings::Percussion(settings) => {
            settings.validate().map_err(anyhow::Error::msg)?;
            &[]
        }
        ModuleSettings::PitchSweep(settings) => {
            return settings.validate().map_err(anyhow::Error::msg);
        }
        ModuleSettings::Sequencer(pattern) => {
            return pattern.validate().map_err(anyhow::Error::msg);
        }
        _ => &[],
    };
    ensure!(
        controls.iter().all(|value| (0.0..=1.0).contains(value)),
        "Knob value outside 0–1"
    );
    Ok(())
}
