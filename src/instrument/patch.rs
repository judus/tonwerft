//! Musical settings for an authored graph. Applying a patch preserves its topology.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::{Endpoint, InstrumentGraph, ModuleSettings, document};
use crate::playback::{KeyboardLayout, VoiceCount};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Patch {
    voices: u8,
    keyboard: KeyboardLayout,
    modules: Vec<ModuleValues>,
    cables: Vec<CableValue>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModuleValues {
    node: String,
    settings: ModuleSettings,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CableValue {
    source: Endpoint,
    target: Endpoint,
    amount: Option<f32>,
}

impl Patch {
    pub(crate) fn matches<'a>(
        &self,
        definition: &InstrumentGraph,
        node_ids: impl ExactSizeIterator<Item = &'a str>,
    ) -> bool {
        self.modules.len() == definition.modules.len()
            && self.modules.len() == node_ids.len()
            && self.cables.len() == definition.cables.len()
            && self
                .modules
                .iter()
                .zip(node_ids)
                .zip(&definition.modules)
                .all(|((module, id), settings)| {
                    module.node == id && module.settings.kind() == settings.kind()
                })
            && self
                .cables
                .iter()
                .zip(&definition.cables)
                .all(|(value, cable)| value.source == cable.source && value.target == cable.target)
    }

    pub(crate) fn capture<'a>(
        graph: &InstrumentGraph,
        node_ids: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        Self {
            voices: graph.voices.get(),
            keyboard: graph.keyboard,
            modules: node_ids
                .into_iter()
                .zip(&graph.modules)
                .map(|(node, &settings)| ModuleValues {
                    node: node.into(),
                    settings,
                })
                .collect(),
            cables: graph
                .cables
                .iter()
                .map(|cable| CableValue {
                    source: cable.source,
                    target: cable.target,
                    amount: cable.amount.as_ref().map(|amount| amount.value),
                })
                .collect(),
        }
    }

    pub(crate) fn apply<'a>(
        &self,
        definition: &InstrumentGraph,
        node_ids: impl ExactSizeIterator<Item = &'a str>,
    ) -> Result<InstrumentGraph> {
        ensure!(
            self.modules.len() == definition.modules.len()
                && self.modules.len() == node_ids.len()
                && self.cables.len() == definition.cables.len(),
            "Patch and instrument have different modules or connections"
        );
        let mut graph = definition.clone();
        graph.voices = VoiceCount::new(self.voices).map_err(anyhow::Error::msg)?;
        graph.keyboard = self.keyboard;
        graph.keyboard.validate().map_err(anyhow::Error::msg)?;
        for ((module, id), settings) in self.modules.iter().zip(node_ids).zip(&mut graph.modules) {
            ensure!(
                module.node == id && module.settings.kind() == settings.kind(),
                "Patch module {} does not match instrument module {id}",
                module.node
            );
            document::validate_settings(module.settings)
                .with_context(|| format!("Invalid patch settings for {id}"))?;
            *settings = module.settings;
        }
        for (index, (value, cable)) in self.cables.iter().zip(&mut graph.cables).enumerate() {
            ensure!(
                value.source == cable.source && value.target == cable.target,
                "Patch connection {} does not match the instrument",
                index + 1
            );
            document::validate_amount(cable.amount.as_ref(), value.amount)
                .with_context(|| format!("Invalid patch amount for connection {}", index + 1))?;
            if let (Some(amount), Some(value)) = (&mut cable.amount, value.amount) {
                amount.value = value;
            }
        }
        Ok(graph)
    }
}
