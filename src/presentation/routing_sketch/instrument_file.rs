//! Binds the instrument document to desktop geometry and panel layout.

use anyhow::{Context, Result, ensure};
use eframe::egui::Pos2;
use std::{collections::HashSet, path::Path};

use super::{
    document,
    model::{Diagram, NodePresentation},
};
pub(super) use crate::instrument::document::InstrumentFile;
use crate::instrument::document::{CableRecord, FORMAT, ModuleRecord, VERSION};

const MAX_COORDINATE: f32 = 10_000_000.0;

impl From<&Diagram> for InstrumentFile {
    fn from(diagram: &Diagram) -> Self {
        Self {
            format: FORMAT.into(),
            version: VERSION,
            id: Some(diagram.patch_owner()),
            voices: diagram.graph.voices.get(),
            keyboard: diagram.graph.keyboard,
            panel: diagram.panel.clone(),
            appearance: diagram.appearance.clone(),
            modules: diagram
                .nodes()
                .map(|node| ModuleRecord {
                    title: node.title.into(),
                    position: [node.position.x, node.position.y],
                    preview: node.settings,
                    appearance: node.appearance.clone(),
                })
                .collect(),
            cables: diagram
                .graph
                .cables
                .iter()
                .zip(&diagram.cable_notes)
                .map(|(cable, note)| CableRecord {
                    source: cable.source,
                    target: cable.target,
                    amount: cable.amount.as_ref().map(|amount| amount.value),
                    description: note.clone(),
                })
                .collect(),
        }
    }
}

impl InstrumentFile {
    pub(super) fn capture(diagram: &Diagram) -> Result<Self> {
        ensure!(
            diagram.node_views.len() == diagram.graph.modules.len(),
            "Missing module presentation"
        );
        ensure!(
            diagram.cable_notes.len() == diagram.graph.cables.len(),
            "Missing cable presentation"
        );
        let instrument = Self::from(diagram);
        instrument.graph()?;
        instrument.validate_presentation()?;
        Ok(instrument)
    }

    fn validate_presentation(&self) -> Result<()> {
        self.appearance
            .validate()
            .context("Invalid instrument appearance")?;
        let mut titles = HashSet::new();
        for (index, module) in self.modules.iter().enumerate() {
            module
                .appearance
                .validate()
                .with_context(|| format!("Invalid appearance for {}", module.title))?;
            ensure!(
                !module.title.trim().is_empty(),
                "Module {} has an empty name",
                index + 1
            );
            ensure!(
                titles.insert(module.title.as_str()),
                "Duplicate module name: {}",
                module.title
            );
            ensure!(
                module
                    .position
                    .iter()
                    .all(|coordinate| (-MAX_COORDINATE..=MAX_COORDINATE).contains(coordinate)),
                "Module {} has an invalid position",
                module.title
            );
        }
        if let Some(panel) = &self.panel {
            let mut placed = HashSet::new();
            for section in &panel.sections {
                ensure!(
                    !section.title.trim().is_empty() && !section.modules.is_empty(),
                    "Invalid instrument panel section"
                );
                for &module in &section.modules {
                    ensure!(
                        self.modules
                            .get(module)
                            .is_some_and(|record| record.preview.kind().has_controls()),
                        "Invalid instrument panel module {module}"
                    );
                    ensure!(
                        placed.insert(module),
                        "Duplicate instrument panel module {module}"
                    );
                }
            }
            let count = self
                .modules
                .iter()
                .filter(|record| record.preview.kind().has_controls())
                .count();
            ensure!(placed.len() == count, "Instrument panel is missing modules");
        }
        Ok(())
    }

    pub(super) fn into_diagram(self) -> Result<Diagram> {
        let graph = self.graph()?;
        self.validate_presentation()?;
        let node_views = self
            .modules
            .into_iter()
            .map(|module| {
                let [x, y] = module.position;
                NodePresentation {
                    title: module.title,
                    position: Pos2::new(x, y),
                    appearance: module.appearance,
                }
            })
            .collect();
        let cable_notes = self
            .cables
            .into_iter()
            .map(|cable| cable.description)
            .collect();
        Ok(Diagram {
            instrument_id: self.id,
            appearance: self.appearance,
            graph,
            node_views,
            cable_notes,
            panel: self.panel,
            selected: None,
        })
    }
}

pub(super) fn changed(baseline: &Diagram, draft: &Diagram) -> Result<bool> {
    Ok(serde_json::to_vec(&InstrumentFile::from(baseline))?
        != serde_json::to_vec(&InstrumentFile::from(draft))?)
}

pub(super) fn load(path: &Path) -> Result<Diagram> {
    document::read::<InstrumentFile>(path)?.into_diagram()
}

pub(super) fn save(diagram: &Diagram, path: &Path) -> Result<()> {
    document::write(path, &InstrumentFile::capture(diagram)?)
}

#[cfg(test)]
mod tests {
    use super::{Diagram, InstrumentFile, VERSION, load, save};
    use crate::instrument::ModuleSettings;
    use crate::oscillator::Waveform;
    use crate::presentation::routing_sketch::{
        examples::{modulation_study, starter},
        model::{Endpoint, ModuleKind, SocketId},
    };
    use anyhow::{Context, Result};
    use eframe::egui::Pos2;

    #[test]
    fn appearance_round_trips_and_preserves_the_playback_graph() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("Appearance.madinstrument");
        let mut original = modulation_study();
        let graph = original.graph.clone();
        let identifier = original.node(0).title.to_owned();
        original.appearance.label = Some("Stage synth".into());
        original.appearance.color = Some([118, 66, 193]);
        original.node_views[0].appearance.label = Some("Human label".into());
        original.node_views[0].appearance.color = Some([18, 167, 90]);

        save(&original, &path)?;
        let mut restored = load(&path)?;
        assert_eq!(restored.appearance.label_or("Default"), "Stage synth");
        assert_eq!(restored.node(0).title, identifier);
        assert_eq!(restored.node(0).label(), "Human label");
        assert_eq!(restored.module_color(0), Some([18, 167, 90]));
        assert_eq!(restored.module_color(1), Some([118, 66, 193]));
        assert!(restored.graph == graph);

        restored.node_views[0].appearance.color = None;
        assert_eq!(restored.module_color(0), Some([118, 66, 193]));
        Ok(())
    }

    #[test]
    fn restores_distinct_modules_positions_and_cable_settings_from_disk() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let destination = directory.path().join("routing.madinstrument");
        let mut original = modulation_study();
        original.graph.voices = crate::playback::VoiceCount::new(12).map_err(anyhow::Error::msg)?;
        original.remove(super::super::model::EditTarget::Node(1));
        let position = Pos2::new(-470.0, 960.25);
        let added = original.add_module(ModuleKind::Oscillator, position);
        let ModuleSettings::Oscillator(module) = &mut original.graph.modules[added] else {
            anyhow::bail!("Expected an oscillator");
        };
        module.shape = Waveform::Saw;
        module.level = 0.35;
        module.transpose = 7;
        original.connect(
            SocketId {
                endpoint: Endpoint { node: 2, port: 0 },
                output: true,
            },
            SocketId {
                endpoint: Endpoint {
                    node: added,
                    port: 1,
                },
                output: false,
            },
        );
        let connection = original.graph.cables.last_mut().context("Missing cable")?;
        connection
            .amount
            .as_mut()
            .context("Missing modulation amount")?
            .value = -2.75;

        save(&original, &destination)?;
        let restored = load(&destination)?;
        assert_eq!(restored.graph.voices.get(), 12);
        assert_eq!(restored.node(added).title, "Oscillator 2");
        assert_eq!(restored.node(added).position, position);
        let ModuleSettings::Oscillator(oscillator) = &restored.graph.modules[added] else {
            anyhow::bail!("Expected the second oscillator");
        };
        assert_eq!(oscillator.shape, Waveform::Saw);
        assert_eq!(oscillator.transpose, 7);
        assert!((oscillator.level - 0.35).abs() < f32::EPSILON);
        let cable = restored
            .graph
            .cables
            .last()
            .context("Missing restored cable")?;
        assert_eq!(cable.source, Endpoint { node: 2, port: 0 });
        assert_eq!(
            cable.target,
            Endpoint {
                node: added,
                port: 1
            }
        );
        assert!(
            (cable
                .amount
                .as_ref()
                .context("Missing restored amount")?
                .value
                + 2.75)
                .abs()
                < f32::EPSILON
        );
        assert_eq!(
            serde_json::to_value(InstrumentFile::from(&original))?,
            serde_json::to_value(InstrumentFile::from(&restored))?
        );
        Ok(())
    }

    #[test]
    fn jam_round_trips_muted_pitch_hits_and_sweep_settings() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let destination = directory.path().join("jam.madinstrument");
        let mut diagram = crate::presentation::routing_sketch::examples::jam();
        let pattern = diagram
            .graph
            .modules
            .iter_mut()
            .find_map(|module| match module {
                ModuleSettings::Sequencer(pattern) => Some(pattern),
                _ => None,
            })
            .context("Missing jam pattern")?;
        assert!(!pattern.bass[1].enabled);
        pattern.bass[1].note = 43;
        save(&diagram, &destination)?;
        let restored = load(&destination)?;
        assert_eq!(
            serde_json::to_value(InstrumentFile::from(&diagram))?,
            serde_json::to_value(InstrumentFile::from(&restored))?
        );
        Ok(())
    }

    #[test]
    fn rejects_duplicate_and_missing_instrument_modules_from_disk() -> Result<()> {
        use crate::presentation::routing_sketch::panel_layout::PanelLayout;
        let mut patch = starter();
        patch.panel = Some(PanelLayout::generate(&patch));
        let mut doc = InstrumentFile::from(&patch);
        let panel = doc.panel.as_mut().context("Missing panel")?;
        let modules = &mut panel.sections[0].modules;
        let last = modules.pop().context("Missing module")?;
        modules.push(modules[0]);
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("invalid-panel.madinstrument");
        std::fs::write(&file, serde_json::to_vec(&doc)?)?;
        let error = load(&file).err().context("Duplicate module accepted")?;
        assert!(
            error
                .to_string()
                .starts_with("Duplicate instrument panel module")
        );

        let panel = doc.panel.as_mut().context("Missing panel")?;
        panel.sections[0].modules.pop();
        std::fs::write(&file, serde_json::to_vec(&doc)?)?;
        let error = load(&file).err().context("Incomplete panel accepted")?;
        assert_eq!(error.to_string(), "Instrument panel is missing modules");

        let panel = doc.panel.as_mut().context("Missing panel")?;
        panel.sections[0].modules.push(last);
        std::fs::write(&file, serde_json::to_vec(&doc)?)?;
        load(&file)?;
        Ok(())
    }

    #[test]
    fn rejects_unsupported_versions_and_broken_cable_references() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let destination = directory.path().join("invalid.madinstrument");
        let mut document = InstrumentFile::from(&starter());
        for version in [VERSION - 1, VERSION + 1] {
            document.version = version;
            std::fs::write(&destination, serde_json::to_vec(&document)?)?;
            let error = load(&destination)
                .err()
                .context("Version must be rejected")?;
            assert_eq!(
                error.to_string(),
                format!("Unsupported instrument version {version} (expected {VERSION})")
            );
        }

        document.version = VERSION;
        for count in [0, 17] {
            document.voices = count;
            std::fs::write(&destination, serde_json::to_vec(&document)?)?;
            let error = load(&destination)
                .err()
                .context("Invalid voice count must be rejected")?;
            assert_eq!(error.to_string(), "Voice count must be between 1 and 16");
        }
        document.voices = crate::playback::VoiceCount::default().get();
        document.cables[0].source.port = usize::MAX;
        std::fs::write(&destination, serde_json::to_vec(&document)?)?;
        let error = load(&destination)
            .err()
            .context("Invalid port must be rejected")?;
        assert_eq!(
            format!("{error:#}"),
            "Invalid cable 1: Source port is missing"
        );
        Ok(())
    }

    #[test]
    fn invalid_patch_cannot_overwrite_existing_copy() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let destination = directory.path().join("preserved.madinstrument");
        let mut diagram = starter();
        save(&diagram, &destination)?;
        let previous = std::fs::read(&destination)?;
        diagram.node_views[0].position.x = f32::NAN;
        assert!(save(&diagram, &destination).is_err());
        assert_eq!(std::fs::read(&destination)?, previous);
        Ok(())
    }

    #[test]
    fn preserves_an_empty_patch_and_replaces_the_previous_file() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let destination = directory.path().join("empty.madinstrument");
        save(&starter(), &destination)?;
        let empty = Diagram::default();
        save(&empty, &destination)?;
        let restored = load(&destination)?;
        assert!(restored.node_views.is_empty());
        assert!(restored.graph.cables.is_empty());
        Ok(())
    }
}
