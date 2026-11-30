use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};

use crate::{
    application::midi::{ControlTarget, Routing},
    instrument::controls::Parameter,
    playback::rack::mix::ChannelMix,
};

use super::super::{document, editor::Editor, instrument_file, model::Diagram};

pub(super) struct Instrument {
    pub(super) name: String,
    pub(super) path: Option<PathBuf>,
    pub(super) diagram: Diagram,
}

impl Instrument {
    pub(super) fn label(&self) -> &str {
        self.diagram.appearance.label_or(&self.name)
    }

    // Callers resolve linked files to a canonical path before adding them to a session.
    pub(super) fn load(path: PathBuf) -> Result<Self> {
        let name = name_from_path(&path)?;
        let diagram = instrument_file::load(&path)?;
        Ok(Self {
            name,
            path: Some(path),
            diagram,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Device {
    pub(super) id: usize,
    pub(super) instrument: usize,
    pub(super) powered: bool,
    pub(super) mix: ChannelMix,
    pub(super) routes: [Option<usize>; 2],
}

pub(super) struct Session {
    pub(super) instruments: Vec<Instrument>,
    pub(super) devices: Vec<Device>,
    pub(super) selected: Option<usize>,
    pub(super) midi: Routing,
    pub(super) master_level: f64,
    next_device: usize,
    pub(super) editor: Option<Editor>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            instruments: Vec::new(),
            devices: Vec::new(),
            selected: None,
            midi: Routing::default(),
            master_level: 1.0,
            next_device: 0,
            editor: None,
        }
    }
}

impl Session {
    pub(super) fn add(&mut self, instrument: usize) {
        self.place(instrument, true);
    }

    fn place(&mut self, instrument: usize, powered: bool) {
        let id = self.next_device;
        self.next_device += 1;
        self.devices.push(Device {
            id,
            instrument,
            powered,
            mix: ChannelMix::default(),
            routes: [None; 2],
        });
        self.selected = Some(id);
    }

    pub(super) fn replace_rack(
        &mut self,
        instruments: Vec<Instrument>,
        devices: impl IntoIterator<Item = (usize, bool)>,
    ) {
        self.instruments = instruments;
        self.midi = Routing::default();
        self.devices.clear();
        for (instrument, powered) in devices {
            self.place(instrument, powered);
        }
        self.selected = self
            .devices
            .iter()
            .find(|device| device.powered)
            .or_else(|| self.devices.first())
            .map(|device| device.id);
    }

    pub(super) fn add_example(&mut self, name: &str, diagram: Diagram) {
        let index = self.instruments.len();
        self.instruments.push(Instrument {
            name: name.into(),
            path: None,
            diagram,
        });
        self.add(index);
    }

    pub(super) fn add_file(&mut self, path: &Path) -> Result<String> {
        let path = path
            .canonicalize()
            .with_context(|| format!("Could not open {}", path.display()))?;
        let index = if let Some(index) = self.find_file(&path) {
            index
        } else {
            let instrument = Instrument::load(path)?;
            let index = self.instruments.len();
            self.instruments.push(instrument);
            index
        };
        self.add(index);
        Ok(self.instruments[index].label().to_owned())
    }

    fn find_file(&self, path: &Path) -> Option<usize> {
        self.instruments
            .iter()
            .position(|instrument| instrument.path.as_deref() == Some(path))
    }

    pub(super) fn selected_device(&self) -> Option<&Device> {
        let id = self.selected?;
        self.devices.iter().find(|device| device.id == id)
    }

    pub(super) fn move_device(&mut self, id: usize, slot: usize) -> bool {
        let Some(source) = self.devices.iter().position(|device| device.id == id) else {
            return false;
        };
        let destination = slot - usize::from(slot > source);
        if source == destination {
            return false;
        }
        let device = self.devices.remove(source);
        self.devices.insert(destination, device);
        true
    }

    pub(super) fn remove(&mut self, index: usize) {
        let removed = self.devices.remove(index);
        self.midi.remove_device(removed.id);
        for device in &mut self.devices {
            for route in &mut device.routes {
                if *route == Some(removed.id) {
                    *route = None;
                }
            }
        }
        if self.selected == Some(removed.id) {
            self.selected = self
                .devices
                .get(index)
                .or_else(|| self.devices.last())
                .map(|device| device.id);
        }
    }

    pub(super) fn edit(&mut self, index: usize) {
        let device = &self.devices[index];
        self.selected = Some(device.id);
        let source = device.instrument;
        self.editor = Some(Editor::open(
            source,
            self.instruments[source].diagram.clone(),
        ));
    }

    pub(super) fn default_name(&self, source: Option<usize>) -> &str {
        source.map_or("Untitled Instrument", |index| {
            self.instruments[index].name.as_str()
        })
    }

    pub(super) fn has_edits(&self, editor: &Editor) -> Result<bool> {
        let empty = Diagram::default();
        let baseline = editor
            .source
            .map_or(&empty, |source| &self.instruments[source].diagram);
        instrument_file::changed(baseline, &editor.diagram)
    }

    pub(super) fn save(&mut self, path: &Path) -> Result<String> {
        let path = instrument_path(path)?;
        let existing = self.find_file(&path);
        let editor = self
            .editor
            .as_mut()
            .context("No instrument editor is open")?;
        let source = editor.source;
        ensure!(
            existing.is_none_or(|index| source == Some(index)),
            "This file is already used by another instrument in the session"
        );
        let name = name_from_path(&path)?;
        instrument_file::save(&editor.diagram, &path)?;
        let instrument = Instrument {
            name,
            path: Some(path),
            diagram: std::mem::take(&mut editor.diagram),
        };
        let label = instrument.label().to_owned();
        self.editor = None;
        if let Some(index) = source {
            self.instruments[index] = instrument;
            let devices = &self.devices;
            let instruments = &self.instruments;
            self.midi.bindings.retain(|binding| {
                let target = &binding.target;
                devices
                    .iter()
                    .find(|device| device.id == target.device)
                    .is_some_and(|device| {
                        control_index(&instruments[device.instrument].diagram, target).is_some()
                    })
            });
        } else {
            self.instruments.push(instrument);
        }
        Ok(label)
    }

    pub(super) fn control_position(&self, target: &ControlTarget) -> Option<(usize, usize)> {
        let instrument = self
            .devices
            .iter()
            .find(|device| device.id == target.device)?
            .instrument;
        let index = control_index(&self.instruments[instrument].diagram, target)?;
        Some((instrument, index))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn apply_midi_control(&mut self, change: crate::application::midi::ControlChange) {
        if let Some(binding) = self
            .midi
            .bindings
            .iter()
            .find(|binding| binding.cc == change.number)
            && let Some((instrument, index)) = self.control_position(&binding.target)
        {
            let settings = &mut self.instruments[instrument].diagram.graph.modules[index];
            let position = f32::from(change.value) / 127.0;
            let parameter = binding.target.parameter;
            parameter.set(settings, position, change.presses);
            if let Some(editor) = self
                .editor
                .as_mut()
                .filter(|editor| editor.source == Some(instrument))
                && let Some(index) = control_index(&editor.diagram, &binding.target)
            {
                parameter.set(
                    &mut editor.diagram.graph.modules[index],
                    position,
                    change.presses,
                );
            }
        }
    }

    pub(super) fn audition(&self) -> Option<Audition> {
        if self.editor.is_some() {
            return Some(Audition::Editor);
        }
        let device = self.selected_device()?;
        device.powered.then_some(Audition::Device(device.id))
    }
}

pub(super) fn control_index(diagram: &Diagram, target: &ControlTarget) -> Option<usize> {
    diagram.nodes().position(|node| {
        node.title == target.module && Parameter::choices(node.settings).contains(&target.parameter)
    })
}

fn instrument_path(path: &Path) -> Result<PathBuf> {
    if path.try_exists()? {
        return Ok(path.canonicalize()?);
    }
    let name = path.file_name().context("Choose an instrument file name")?;
    Ok(fs::canonicalize(document::directory(path))?.join(name))
}

fn name_from_path(path: &Path) -> Result<String> {
    Ok(path
        .file_stem()
        .context("Choose an instrument file name")?
        .to_string_lossy()
        .into_owned())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Audition {
    Editor,
    Device(usize),
}

#[cfg(test)]
mod tests {
    use super::{Audition, Session};
    use crate::presentation::routing_sketch::{
        editor::Editor, examples, instrument_file, panel_layout::PanelLayout,
    };
    use anyhow::{Context, Result};
    use eframe::egui::Vec2;

    #[test]
    fn newly_saved_instrument_can_be_added_and_reopened_in_a_fresh_session() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("Synth.madinstrument");
        let mut editor = Editor::default();
        editor.diagram = examples::starter();
        editor.diagram.panel = Some(PanelLayout::generate(&editor.diagram));
        let mut authoring = Session {
            editor: Some(editor),
            ..Session::default()
        };
        assert!(authoring.has_edits(authoring.editor.as_ref().context("Missing draft")?)?);
        assert_eq!(authoring.save(&path)?, "Synth");
        assert!(authoring.devices.is_empty());
        assert!(authoring.editor.is_none());

        let mut rack = Session::default();
        rack.add_file(&path)?;
        rack.edit(0);
        let editor = rack.editor.as_ref().context("Missing reopened editor")?;
        assert!(!editor.diagram.graph.cables.is_empty());
        assert!(editor.diagram.panel.is_some());
        assert!(!rack.has_edits(editor)?);
        Ok(())
    }

    #[test]
    fn moving_a_device_preserves_the_selected_slot_and_handles_both_rack_ends() {
        let mut rack = Session::default();
        for name in ["First", "Second", "Third"] {
            rack.add_example(name, super::Diagram::default());
        }
        let first = rack.devices[0].id;
        let last = rack.devices[2].id;
        let selected = rack.audition();
        assert!(!rack.move_device(first, 1));
        assert!(rack.move_device(last, 0));
        assert_eq!(rack.devices[0].id, last);
        assert_eq!(rack.audition(), selected);
        assert!(rack.move_device(last, 3));
        assert_eq!(rack.devices[2].id, last);
        assert!(!rack.move_device(last, 3));
        assert_eq!(rack.audition(), selected);
    }

    #[test]
    fn cancelling_or_failing_a_save_keeps_live_definitions_and_other_files_intact() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("First.madinstrument");
        let other = directory.path().join("Second.madinstrument");
        instrument_file::save(&examples::starter(), &path)?;
        instrument_file::save(&examples::xm_voice(), &other)?;
        let mut rack = Session::default();
        rack.add_file(&path)?;
        rack.add_file(&other)?;
        rack.add_file(&path)?;
        assert_eq!(rack.devices[0].instrument, rack.devices[2].instrument);
        let baseline = rack.instruments[0].diagram.node(0).position;
        let other_baseline = rack.instruments[1].diagram.node(0).position;
        let other_file = std::fs::read(&other)?;

        rack.edit(0);
        rack.editor
            .as_mut()
            .context("Missing draft")?
            .diagram
            .node_views[0]
            .position += Vec2::splat(25.0);
        assert!(rack.save(&other).is_err());
        assert_eq!(std::fs::read(&other)?, other_file);
        assert_eq!(rack.instruments[0].diagram.node(0).position, baseline);
        rack.editor = None;
        rack.edit(2);
        assert_eq!(
            rack.editor
                .as_ref()
                .context("Missing draft")?
                .diagram
                .node(0)
                .position,
            baseline
        );

        let updated = baseline + Vec2::splat(50.0);
        rack.editor
            .as_mut()
            .context("Missing draft")?
            .diagram
            .node_views[0]
            .position = updated;
        rack.save(&path)?;
        for device in [&rack.devices[0], &rack.devices[2]] {
            assert_eq!(
                rack.instruments[device.instrument].diagram.node(0).position,
                updated
            );
        }
        assert_eq!(instrument_file::load(&path)?.node(0).position, updated);
        assert_eq!(rack.instruments[1].diagram.node(0).position, other_baseline);

        let selected = rack.devices[2].id;
        rack.devices[2].powered = false;
        assert!(rack.audition().is_none());
        assert!(rack.devices[0].powered);
        rack.remove(0);
        assert_eq!(rack.selected, Some(selected));
        rack.remove(1);
        assert_eq!(rack.audition(), Some(Audition::Device(rack.devices[0].id)));
        assert_eq!(instrument_file::load(&path)?.node(0).position, updated);
        Ok(())
    }
}
