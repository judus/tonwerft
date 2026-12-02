use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    path::{Path, PathBuf},
};

use crate::{
    application::midi::Routing,
    effects::Settings as EffectSettings,
    instrument::patch::Patch,
    playback::rack::{
        effects::Target,
        mix::{ChannelMix, validate_level},
    },
    sequencer::arrangement::Arrangement,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::{
    super::{
        document,
        instrument_file::{self, InstrumentFile},
        model::Diagram,
    },
    patch_file,
    patch_library::{Library, PatchEntry, Source},
    session::{Device, Instrument, RackEffect, Session, control_index},
};

const FORMAT: &str = "madsynth.rack";
const VERSION: u32 = 7;
const FIRST_ARRANGEMENT_VERSION: u32 = 6;
const FIRST_EFFECT_VERSION: u32 = 5;
const RACK_WITHOUT_PATCHES: u32 = 2;
const RACK_WITH_FILE_PATCHES: u32 = 3;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RackFile {
    format: String,
    version: u32,
    instruments: Vec<InstrumentRecord>,
    devices: Vec<DeviceRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    effects: Vec<EffectRecord>,
    #[serde(default, skip_serializing_if = "Arrangement::is_default")]
    arrangement: Arrangement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    keyboard: Option<usize>,
    master_level: f64,
    #[serde(default = "unity")]
    return_level: f64,
    #[serde(default, skip_serializing_if = "Routing::is_empty")]
    midi: Routing,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
enum InstrumentRecord {
    Linked {
        path: PathBuf,
    },
    Embedded {
        name: String,
        instrument: InstrumentFile,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceRecord {
    instrument: usize,
    powered: bool,
    mix: ChannelMix,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    routes: Option<[Option<usize>; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    patch: Option<PatchRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    settings: Option<Patch>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PatchRecord {
    Source(Source),
    FilePath(PathBuf),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectRecord {
    settings: EffectSettings,
    powered: bool,
    target: Option<EffectTarget>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum EffectTarget {
    Channel(usize),
    Return,
    Master,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Storage {
    Linked,
    Portable,
}

impl EffectRecord {
    fn capture(effect: &RackEffect, slots: &HashMap<usize, usize>) -> Result<Self> {
        let target = match effect.target {
            Some(Target::Channel(id)) => Some(EffectTarget::Channel(
                *slots
                    .get(&id)
                    .context("Effect insert points to a missing rack channel")?,
            )),
            Some(Target::Master) => Some(EffectTarget::Master),
            Some(Target::Return) => Some(EffectTarget::Return),
            None => None,
        };
        Ok(Self {
            settings: effect.settings.validate().map_err(anyhow::Error::msg)?,
            powered: effect.powered,
            target,
        })
    }
}

impl RackFile {
    fn capture(session: &Session, directory: &Path, storage: Storage) -> Result<Self> {
        let mut instruments = Vec::new();
        let mut definitions = Vec::new();
        let mut indexes = HashMap::new();
        let slots: HashMap<_, _> = session
            .devices
            .iter()
            .enumerate()
            .map(|(index, device)| (device.id, index))
            .collect();
        let mut devices = Vec::with_capacity(session.devices.len());
        for device in &session.devices {
            device
                .mix
                .validate()
                .map_err(anyhow::Error::msg)
                .context("Invalid rack channel mix")?;
            let index = match indexes.entry(device.instrument) {
                Entry::Occupied(entry) => *entry.get(),
                Entry::Vacant(entry) => {
                    let index = instruments.len();
                    let instrument = &session.instruments[device.instrument];
                    let (record, definition) =
                        InstrumentRecord::capture(instrument, directory, storage)?;
                    instruments.push(record);
                    definitions.push(definition);
                    *entry.insert(index)
                }
            };
            let mut routes = [None; 2];
            for (record, target) in routes.iter_mut().zip(device.routes) {
                if let Some(target) = target {
                    *record = Some(
                        *slots
                            .get(&target)
                            .context("Sequencer route points to a missing rack device")?,
                    );
                }
            }
            let record = DeviceRecord::capture(
                device,
                index,
                routes,
                &definitions[index],
                directory,
                &session.patch_library,
                storage,
            )
            .with_context(|| format!("Could not save rack slot {}", devices.len() + 1))?;
            devices.push(record);
        }
        let keyboard = session
            .selected
            .map(|id| {
                slots
                    .get(&id)
                    .copied()
                    .context("Keyboard target points to a missing rack instrument")
            })
            .transpose()?;
        session
            .midi
            .validate(|target| session.control_position(target).is_some())?;
        validate_level(session.master_level)
            .map_err(anyhow::Error::msg)
            .context("Invalid master level")?;
        let midi = session.midi.remap(|id| slots.get(&id).copied())?;
        let arrangement = session
            .arrangement
            .remap(|id| slots.get(&id).copied())
            .map_err(anyhow::Error::msg)?;
        let effects = session
            .effects
            .iter()
            .map(|effect| EffectRecord::capture(effect, &slots))
            .collect::<Result<_>>()?;
        Ok(Self {
            format: FORMAT.into(),
            version: VERSION,
            instruments,
            devices,
            effects,
            arrangement,
            keyboard,
            master_level: session.master_level,
            return_level: session.return_level,
            midi,
        })
    }

    fn restore(self, session: &mut Session, directory: &Path) -> Result<()> {
        ensure!(self.format == FORMAT, "Invalid MadSynth rack format");
        self.validate_version()?;
        validate_level(self.master_level)
            .map_err(anyhow::Error::msg)
            .context("Invalid master level")?;
        self.validate_effects()?;
        let arrangement = self
            .arrangement
            .remap(|slot| (slot < self.devices.len()).then_some(slot))
            .map_err(anyhow::Error::msg)?;
        self.validate_devices()?;
        ensure!(
            self.keyboard.is_none_or(|slot| slot < self.devices.len()),
            "Keyboard target points to a missing rack instrument"
        );
        let mut paths = HashSet::new();
        let mut instruments = Vec::with_capacity(self.instruments.len());
        for record in self.instruments {
            let instrument = record.restore(directory)?;
            if let Some(path) = &instrument.path {
                ensure!(
                    paths.insert(path.clone()),
                    "Duplicate linked instrument {}",
                    path.display()
                );
            }
            instruments.push(instrument);
        }
        ensure!(
            self.midi
                .destination
                .is_none_or(|index| index < self.devices.len()),
            "MIDI destination points to a missing rack instrument"
        );
        let settings = self
            .devices
            .iter()
            .enumerate()
            .map(|(index, device)| {
                device
                    .restore(
                        &instruments[device.instrument].diagram,
                        directory,
                        &session.patch_library,
                    )
                    .with_context(|| format!("Could not load settings for rack slot {}", index + 1))
            })
            .collect::<Result<Vec<_>>>()?;
        self.midi.validate(|target| {
            settings
                .get(target.device)
                .is_some_and(|(diagram, _)| control_index(diagram, target).is_some())
        })?;
        session.replace_rack(
            instruments,
            self.devices
                .iter()
                .map(|device| (device.instrument, device.powered)),
        );
        let ids: Vec<_> = session.devices.iter().map(|device| device.id).collect();
        session.midi = self.midi.remap(|index| ids.get(index).copied())?;
        session.master_level = self.master_level;
        session.return_level = self.return_level;
        if let Some(slot) = self.keyboard {
            session.selected = Some(ids[slot]);
        }
        session.arrangement = arrangement
            .remap(|index| ids.get(index).copied())
            .map_err(anyhow::Error::msg)?;
        for ((slot, saved), (diagram, patch)) in
            session.devices.iter_mut().zip(self.devices).zip(settings)
        {
            slot.mix = saved.mix;
            slot.routes = saved
                .routes
                .unwrap_or_default()
                .map(|target| target.map(|index| ids[index]));
            slot.diagram = diagram;
            slot.patch = patch;
        }
        for effect in self.effects {
            let target = effect.target.map(|target| match target {
                EffectTarget::Channel(index) => Target::Channel(ids[index]),
                EffectTarget::Master => Target::Master,
                EffectTarget::Return => Target::Return,
            });
            session.place_effect(effect.settings, target, effect.powered);
        }
        Ok(())
    }

    fn validate_devices(&self) -> Result<()> {
        let mut referenced = HashSet::new();
        for (index, device) in self.devices.iter().enumerate() {
            ensure!(
                device.instrument < self.instruments.len(),
                "Rack slot {} references a missing instrument",
                index + 1
            );
            device
                .mix
                .validate()
                .map_err(anyhow::Error::msg)
                .with_context(|| format!("Rack slot {} has an invalid channel mix", index + 1))?;
            for target in device.routes.unwrap_or_default().into_iter().flatten() {
                ensure!(
                    target < self.devices.len() && target != index,
                    "Rack slot {} has an invalid sequencer destination",
                    index + 1
                );
            }
            referenced.insert(device.instrument);
        }
        ensure!(
            referenced.len() == self.instruments.len(),
            "Rack contains an unused instrument definition"
        );
        Ok(())
    }

    fn validate_effects(&self) -> Result<()> {
        validate_level(self.return_level)
            .map_err(anyhow::Error::msg)
            .context("Invalid shared return level")?;
        let aux_count = self
            .effects
            .iter()
            .filter(|effect| matches!(effect.target, Some(EffectTarget::Return)))
            .count();
        ensure!(
            aux_count <= 1,
            "The shared stereo return can host one effect"
        );
        ensure!(
            self.version == VERSION
                || (aux_count == 0
                    && self.return_level.to_bits() == unity().to_bits()
                    && self.devices.iter().all(|device| device.mix.send == 0.0)),
            "Shared sends and return require rack version {VERSION}"
        );
        for (index, effect) in self.effects.iter().enumerate() {
            effect
                .settings
                .validate()
                .map_err(anyhow::Error::msg)
                .with_context(|| format!("Invalid effect settings at rack effect {}", index + 1))?;
            if let Some(EffectTarget::Channel(channel)) = effect.target {
                ensure!(
                    channel < self.devices.len(),
                    "Rack effect {} points to a missing channel",
                    index + 1
                );
            }
        }
        Ok(())
    }

    fn validate_version(&self) -> Result<()> {
        ensure!(
            (RACK_WITHOUT_PATCHES..=VERSION).contains(&self.version),
            "Unsupported rack version {}",
            self.version
        );
        ensure!(
            self.version >= FIRST_EFFECT_VERSION || self.effects.is_empty(),
            "Rack effects require rack version {FIRST_EFFECT_VERSION} or later"
        );
        ensure!(
            self.version >= FIRST_ARRANGEMENT_VERSION || self.arrangement.is_default(),
            "Rack arrangements require rack version {FIRST_ARRANGEMENT_VERSION} or later"
        );
        ensure!(
            self.devices.iter().all(|device| match self.version {
                RACK_WITHOUT_PATCHES => device.patch.is_none() && device.settings.is_none(),
                RACK_WITH_FILE_PATCHES => !matches!(device.patch, Some(PatchRecord::Source(_))),
                4 | 5 => !matches!(
                    device.patch,
                    Some(PatchRecord::FilePath(_) | PatchRecord::Source(Source::Snapshot { .. }))
                ),
                _ => !matches!(device.patch, Some(PatchRecord::FilePath(_))),
            }),
            "Rack patch records do not match rack version {}",
            self.version
        );
        Ok(())
    }
}

impl DeviceRecord {
    fn capture(
        device: &Device,
        instrument: usize,
        routes: [Option<usize>; 2],
        definition: &Diagram,
        directory: &Path,
        library: &Library,
        storage: Storage,
    ) -> Result<Self> {
        let baseline = if let Some(entry) = &device.patch
            && storage == Storage::Linked
        {
            library.load(entry.source.clone(), definition)?.0
        } else {
            definition.clone()
        };
        let settings = if device.diagram.graph == baseline.graph {
            None
        } else {
            let values = patch_file::capture(&device.diagram);
            patch_file::apply(&values, definition)?;
            Some(values)
        };
        let patch = device
            .patch
            .as_ref()
            .map(|entry| {
                let source = if storage == Storage::Portable {
                    Source::snapshot(&entry.name)?
                } else {
                    match &entry.source {
                        Source::File { path } => Source::File {
                            path: document::relative_to(path, directory).to_owned(),
                        },
                        source => source.clone(),
                    }
                };
                Ok::<_, anyhow::Error>(PatchRecord::Source(source))
            })
            .transpose()?;
        Ok(Self {
            instrument,
            powered: device.powered,
            mix: device.mix,
            routes: routes.iter().any(Option::is_some).then_some(routes),
            patch,
            settings,
        })
    }

    fn restore(
        &self,
        definition: &Diagram,
        directory: &Path,
        library: &Library,
    ) -> Result<(Diagram, Option<PatchEntry>)> {
        let patch = self
            .patch
            .as_ref()
            .map(|record| match record {
                PatchRecord::FilePath(path) | PatchRecord::Source(Source::File { path }) => {
                    ensure!(!path.as_os_str().is_empty(), "A linked patch path is empty");
                    let path = directory.join(path).canonicalize().with_context(|| {
                        format!("Could not find linked patch {}", path.display())
                    })?;
                    Ok(Source::File { path })
                }
                PatchRecord::Source(source) => Ok(source.clone()),
            })
            .transpose()?;
        let (baseline, patch) = if let Some(source) = patch {
            let (diagram, entry) = library.load(source, definition)?;
            (diagram, Some(entry))
        } else {
            (definition.clone(), None)
        };
        let diagram = if let Some(settings) = &self.settings {
            patch_file::apply(settings, &baseline)?
        } else {
            baseline
        };
        Ok((diagram, patch))
    }
}

impl InstrumentRecord {
    fn capture(
        instrument: &Instrument,
        directory: &Path,
        storage: Storage,
    ) -> Result<(Self, Diagram)> {
        if storage == Storage::Linked
            && let Some(path) = &instrument.path
        {
            // Verify the current source before writing a rack that depends on it.
            let definition = instrument_file::load(path)
                .with_context(|| format!("Could not link instrument {}", instrument.name))?;
            Ok((
                Self::Linked {
                    path: document::relative_to(path, directory).to_owned(),
                },
                definition,
            ))
        } else {
            Ok((
                Self::Embedded {
                    name: instrument.name.clone(),
                    instrument: InstrumentFile::capture(&instrument.diagram)
                        .with_context(|| format!("Invalid instrument {}", instrument.name))?,
                },
                instrument.diagram.clone(),
            ))
        }
    }

    fn restore(self, directory: &Path) -> Result<Instrument> {
        match self {
            Self::Linked { path } => {
                ensure!(
                    !path.as_os_str().is_empty(),
                    "A linked instrument path is empty"
                );
                let path = directory.join(path);
                let resolved = path.canonicalize().with_context(|| {
                    format!("Could not find linked instrument {}", path.display())
                })?;
                Instrument::load(resolved)
                    .with_context(|| format!("Could not load linked instrument {}", path.display()))
            }
            Self::Embedded { name, instrument } => {
                ensure!(
                    !name.trim().is_empty(),
                    "An embedded instrument has an empty name"
                );
                let diagram = instrument
                    .into_diagram()
                    .with_context(|| format!("Invalid embedded instrument {name}"))?;
                Ok(Instrument {
                    name,
                    path: None,
                    diagram,
                })
            }
        }
    }
}

const fn unity() -> f64 {
    1.0
}

pub(super) fn save(session: &Session, path: &Path) -> Result<()> {
    write(session, path, Storage::Linked)
}

pub(super) fn export_portable(session: &Session, path: &Path) -> Result<()> {
    write(session, path, Storage::Portable)
}

fn write(session: &Session, path: &Path, storage: Storage) -> Result<()> {
    let directory = document::directory(path).canonicalize()?;
    if path.try_exists()? {
        let destination = path.canonicalize()?;
        ensure!(
            session.devices.iter().all(|device| {
                session.instruments[device.instrument].path.as_deref() != Some(&destination)
                    && !matches!(&device.patch, Some(PatchEntry { source: Source::File { path }, .. }) if path == &destination)
            }),
            "The rack file would replace a linked instrument or patch"
        );
    }
    let file = RackFile::capture(session, &directory, storage)?;
    file.validate_effects()?;
    document::write(path, &file)
}

pub(super) fn open(session: &mut Session, path: &Path) -> Result<()> {
    let path = path
        .canonicalize()
        .with_context(|| format!("Could not open {}", path.display()))?;
    let rack = document::read::<RackFile>(&path)?;
    rack.restore(session, document::directory(&path))
}

#[cfg(test)]
mod tests {
    use super::{DeviceRecord, RackFile, Session, document, instrument_file, open, save};
    use crate::presentation::routing_sketch::{
        examples, model::ModuleSettings, panel_layout::PanelLayout,
    };
    use anyhow::{Context, Result};
    use eframe::egui::vec2;

    #[test]
    fn rack_round_trips_order_power_and_shared_instruments_after_moving_its_folder() -> Result<()> {
        let workspace = tempfile::tempdir()?;
        let folder = workspace.path().join("Original");
        std::fs::create_dir(&folder)?;
        let path = folder.join("Set.madrack");
        let source = folder.join("Voice.madinstrument");
        let linked = examples::xm_voice();
        instrument_file::save(&linked, &source)?;
        let mut session = Session::default();
        session.add_file(&source)?;
        session.add_example("Custom 2-XM", examples::xm_stack());
        session.add_file(&source)?;
        session.devices[0].powered = false;
        session.devices[1].powered = true;
        session.devices[2].powered = true;

        let embedded = &mut session.instruments[1].diagram;
        let oscillator = embedded
            .graph
            .modules
            .iter_mut()
            .find_map(|module| match module {
                ModuleSettings::Oscillator(oscillator) => Some(oscillator),
                _ => None,
            })
            .context("Missing oscillator")?;
        oscillator.transpose = 5;
        embedded.panel = Some(PanelLayout::generate(embedded));
        let last_id = session.devices[2].id;
        let active = session.audition();
        assert!(session.move_device(session.devices[0].id, 3));
        assert_eq!(session.audition(), active);
        assert_eq!(session.devices[1].id, last_id);
        save(&session, &path)?;

        let moved = workspace.path().join("Moved");
        std::fs::rename(folder, &moved)?;
        let mut restored = Session::default();
        restored.add_example("Previous", examples::starter());
        for _ in 0..last_id {
            restored.add(0);
        }
        open(&mut restored, &moved.join("Set.madrack"))?;
        let actual: Vec<_> = restored
            .devices
            .iter()
            .map(|device| {
                (
                    &*restored.instruments[device.instrument].name,
                    device.powered,
                )
            })
            .collect();
        assert_eq!(
            actual,
            [("Custom 2-XM", true), ("Voice", true), ("Voice", false)]
        );
        assert_eq!(restored.instruments.len(), 2);
        assert_eq!(
            restored.devices[1].instrument,
            restored.devices[2].instrument
        );
        assert_eq!(restored.selected, Some(restored.devices[1].id));
        assert!(restored.devices[0].id > last_id);
        assert!(!instrument_file::changed(
            &session.instruments[1].diagram,
            &restored.instruments[0].diagram
        )?);
        let mut revised = linked;
        revised.node_views[0].position += vec2(60.0, 0.0);
        instrument_file::save(&revised, &moved.join("Voice.madinstrument"))?;
        open(&mut restored, &moved.join("Set.madrack"))?;
        assert!(!instrument_file::changed(
            &revised,
            &restored.instruments[1].diagram
        )?);
        Ok(())
    }

    #[test]
    fn reordered_rack_preserves_the_sequencer_destination_and_mixer() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("Routed.madrack");
        let mut current = Session::default();
        current.add_example("Keys", examples::starter());
        current.add_example("Bass", examples::xm_voice());
        current.add_example("Steps", examples::sequencer());
        let destination = current.devices[1].id;
        current.devices[2].routes[0] = Some(destination);
        let mix = super::ChannelMix {
            level: 0.5,
            balance: -0.4,
            muted: true,
            solo: true,
            ..super::ChannelMix::default()
        };
        current.devices[1].mix = mix;
        current.master_level = 0.8;
        assert!(current.move_device(destination, 0));
        save(&current, &path)?;

        let mut restored = Session::default();
        open(&mut restored, &path)?;
        assert_eq!(
            restored.instruments[restored.devices[0].instrument].name,
            "Bass"
        );
        assert_eq!(
            restored.devices[2].routes,
            [Some(restored.devices[0].id), None]
        );
        assert_eq!(restored.devices[0].mix, mix);
        assert_eq!(restored.master_level.to_bits(), 0.8_f64.to_bits());
        restored.remove(0);
        assert_eq!(restored.devices[1].routes, [None, None]);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn midi_assignments_survive_rack_reorder_reload_and_remove() -> Result<()> {
        use crate::{
            application::midi::{ControlChange, ControlTarget},
            instrument::controls::Parameter,
        };
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("Midi.madrack");
        let mut current = Session::default();
        current.add_example("Bass", examples::starter());
        current.add_example("Keys", examples::xm_voice());
        let destination = current.devices[1].id;
        let diagram = &mut current.instruments[1].diagram;
        let (filter, filter_name) = diagram
            .nodes()
            .enumerate()
            .find_map(|(index, node)| {
                matches!(node.settings, ModuleSettings::Filter(_))
                    .then(|| (index, node.title.to_owned()))
            })
            .context("Missing mapped filter")?;
        diagram.appearance.label = Some("Stage keys".into());
        diagram.node_views[filter].appearance.label = Some("Brightness".into());
        current.midi.destination = Some(destination);
        current.midi.bind(
            21,
            ControlTarget {
                device: destination,
                module: filter_name,
                parameter: Parameter::Cutoff,
            },
        );
        assert!(current.move_device(destination, 0));
        save(&current, &path)?;

        let mut opened = Session::default();
        opened.add_example("Old", examples::starter());
        open(&mut opened, &path)?;
        let new_id = opened.devices[0].id;
        assert_eq!(opened.midi.destination, Some(new_id));
        assert_eq!(opened.midi.bindings[0].target.device, new_id);
        let (instrument, module) = opened
            .control_position(&opened.midi.bindings[0].target)
            .context("Binding lost its module")?;
        assert_eq!(
            opened.instruments[opened.devices[instrument].instrument].label(),
            "Stage keys"
        );
        assert_eq!(
            opened.devices[instrument].diagram.node(module).label(),
            "Brightness"
        );
        opened.apply_midi_control(ControlChange {
            number: 21,
            value: 32,
            presses: 0,
        });
        let ModuleSettings::Filter(filter) =
            opened.devices[instrument].diagram.graph.modules[module]
        else {
            anyhow::bail!("Changed a different module");
        };
        assert_eq!(filter.cutoff.to_bits(), (32.0_f32 / 127.0).to_bits());
        opened.remove(0);
        assert!(opened.midi.is_empty());
        Ok(())
    }

    #[test]
    fn missing_links_and_bad_slot_indexes_leave_the_live_rack_and_previous_save_intact()
    -> Result<()> {
        let workspace = tempfile::tempdir()?;
        let path = workspace.path().join("Set.madrack");
        let link = workspace.path().join("Voice.madinstrument");
        instrument_file::save(&examples::xm_voice(), &link)?;
        let mut saved = Session::default();
        saved.add_file(&link)?;
        save(&saved, &path)?;
        let original = std::fs::read(&path)?;
        let broken = workspace.path().join("Broken.madrack");
        let mut record: RackFile = document::read(&path)?;
        record.devices.push(DeviceRecord {
            instrument: 1,
            powered: true,
            mix: super::ChannelMix::default(),
            routes: None,
            patch: None,
            settings: None,
        });
        document::write(&broken, &record)?;

        let mut live = Session::default();
        live.add_example("Current", examples::starter());
        let selection = live.selected;
        assert!(open(&mut live, &broken).is_err());
        std::fs::remove_file(&link)?;
        let error = open(&mut live, &path)
            .err()
            .context("Missing link was accepted")?;
        assert!(error.to_string().contains("Voice.madinstrument"));
        assert_eq!(live.selected, selection);
        assert_eq!(live.devices.len(), 1);
        assert_eq!(live.instruments[0].name, "Current");

        assert!(save(&saved, &path).is_err());
        assert_eq!(std::fs::read(&path)?, original);
        Ok(())
    }

    #[test]
    fn an_empty_saved_rack_clears_the_current_devices() -> Result<()> {
        let workspace = tempfile::tempdir()?;
        let path = workspace.path().join("Empty.madrack");
        let mut session = Session::default();
        save(&session, &path)?;
        session.add_example("2-XM", examples::xm_stack());
        open(&mut session, &path)?;
        assert!(session.devices.is_empty());
        assert!(session.instruments.is_empty());
        assert!(session.selected.is_none());
        Ok(())
    }
}
