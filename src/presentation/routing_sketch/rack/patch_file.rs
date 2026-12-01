//! File I/O for the settings selected in an instrument's rack slot.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::instrument::patch::Patch;

use super::super::{document, model::Diagram};

const FORMAT: &str = "madsynth.patch";
const VERSION: u32 = 2;
pub(super) const EXTENSION: &str = "madpatch";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PatchFile {
    format: String,
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    instrument: Option<uuid::Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) title: Option<String>,
    settings: Patch,
}

impl PatchFile {
    pub(super) fn bundled(bytes: &[u8]) -> Result<Self> {
        let file: Self = serde_json::from_slice(bytes).context("Invalid bundled patch document")?;
        file.validate_format(false)?;
        Ok(file)
    }

    pub(super) fn matches(&self, definition: &Diagram) -> bool {
        self.instrument == Some(definition.patch_owner())
            && self
                .settings
                .matches(&definition.graph, definition.nodes().map(|node| node.title))
    }

    pub(super) fn apply_to(&self, definition: &Diagram) -> Result<Diagram> {
        if self.version == VERSION {
            ensure!(
                self.instrument == Some(definition.patch_owner()),
                "Patch belongs to a different instrument"
            );
        }
        apply(&self.settings, definition)
    }

    fn validate_format(&self, allow_legacy: bool) -> Result<()> {
        ensure!(self.format == FORMAT, "Invalid MadSynth patch format");
        ensure!(
            (self.version == VERSION && self.instrument.is_some_and(|owner| !owner.is_nil()))
                || (allow_legacy && self.version == 1 && self.instrument.is_none()),
            "Unsupported MadSynth patch version or missing instrument identity"
        );
        Ok(())
    }
}

pub(super) fn capture(diagram: &Diagram) -> Patch {
    Patch::capture(&diagram.graph, diagram.nodes().map(|node| node.title))
}

pub(super) fn apply(patch: &Patch, definition: &Diagram) -> Result<Diagram> {
    let graph = patch.apply(&definition.graph, definition.nodes().map(|node| node.title))?;
    let mut instance = definition.clone();
    instance.graph = graph;
    Ok(instance)
}

pub(super) fn load(path: &Path, definition: &Diagram) -> Result<Diagram> {
    let file = document::read::<PatchFile>(path)?;
    file.validate_format(true)
        .and_then(|()| file.apply_to(definition))
        .with_context(|| format!("Could not apply patch {}", path.display()))
}

pub(super) fn read_user(path: &Path) -> Result<PatchFile> {
    let file = document::read::<PatchFile>(path)?;
    file.validate_format(false)
        .with_context(|| format!("Invalid user patch {}", path.display()))?;
    Ok(file)
}

pub(super) fn save(diagram: &Diagram, path: &Path) -> Result<()> {
    document::write(path, &new_file(diagram, None)?)
}

pub(super) fn save_new(diagram: &Diagram, path: &Path, title: &str) -> Result<()> {
    document::write_new(path, &new_file(diagram, Some(title.to_owned()))?)
}

pub(super) fn save_user(diagram: &Diagram, path: &Path, title: Option<String>) -> Result<()> {
    document::write(path, &new_file(diagram, title)?)
}

fn new_file(diagram: &Diagram, title: Option<String>) -> Result<PatchFile> {
    let settings = capture(diagram);
    settings.apply(&diagram.graph, diagram.nodes().map(|node| node.title))?;
    Ok(PatchFile {
        format: FORMAT.into(),
        version: VERSION,
        instrument: Some(diagram.patch_owner()),
        title,
        settings,
    })
}
