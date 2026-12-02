use std::{fs, path::Path};

use anyhow::{Context, Result};
use serde_json::Value;

use super::{
    super::{document, examples, instrument_file, model::Diagram},
    Rack, Session, patch_file,
    patch_library::{Library, PatchEntry, Source},
    rack_file,
};
use crate::{
    application::Controller,
    generator::{Note, SampleRate},
    instrument::ModuleSettings,
    playback::{Edge, Playback, rack::DeviceFrame},
};

fn export_and_load(session: &mut Session, slot: usize, path: &Path) -> Result<()> {
    session.export_patch(slot, path)?;
    session.load_patch(slot, path)?;
    Ok(())
}

fn set_transpose(diagram: &mut Diagram, transpose: i16) -> Result<()> {
    let osc = diagram
        .graph
        .modules
        .iter_mut()
        .find_map(|module| {
            if let ModuleSettings::Oscillator(osc) = module {
                Some(osc)
            } else {
                None
            }
        })
        .context("Missing oscillator")?;
    osc.transpose = transpose;
    Ok(())
}

fn positive_crossings(frame: &DeviceFrame) -> Result<usize> {
    let rate = SampleRate::new(48_000).map_err(anyhow::Error::msg)?;
    let mut voice = Controller::new(Playback::new(rate), rate).map_err(anyhow::Error::msg)?;
    voice
        .submit(
            frame
                .request
                .as_ref()
                .context("Missing slot playback request")?,
        )
        .map_err(anyhow::Error::msg)?;
    voice
        .note(Edge::press(Note::new(69).map_err(anyhow::Error::msg)?))
        .map_err(anyhow::Error::msg)?;
    for _ in 0..2_400 {
        voice.render_frame();
    }
    let mut previous = voice.render_frame()[0];
    let mut crossings = 0;
    for _ in 0..12_000 {
        let sample = voice.render_frame()[0];
        crossings += usize::from(previous <= 0.0 && sample > 0.0);
        previous = sample;
    }
    Ok(crossings)
}

#[test]
fn rack_recalls_two_patches_of_one_instrument_and_preserves_live_edits() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let folder = directory.path().join("Original");
    fs::create_dir(&folder)?;
    let instrument_path = folder.join("Synth.madinstrument");
    let first_path = folder.join("Low.madpatch");
    let second_path = folder.join("High.madpatch");
    let rack_path = folder.join("Set.madrack");
    let definition = examples::pulse_width();
    instrument_file::save(&definition, &instrument_path)?;

    let mut rack = Rack {
        session: Session::default(),
        ..Rack::default()
    };
    rack.session.add_file(&instrument_path)?;
    rack.session.add_file(&instrument_path)?;
    assert_eq!(rack.session.instruments.len(), 1);
    set_transpose(&mut rack.session.devices[0].diagram, -12)?;
    let low = rack.session.devices[0].diagram.graph.clone();
    export_and_load(&mut rack.session, 0, &first_path)?;
    assert!(rack.session.devices[1].diagram.graph == definition.graph);
    set_transpose(&mut rack.session.devices[1].diagram, 12)?;
    export_and_load(&mut rack.session, 1, &second_path)?;
    assert!(rack.session.devices[0].diagram.graph == low);

    // The saved patch is reusable. This extra change belongs to the rack.
    let graph = &mut rack.session.devices[1].diagram.graph;
    graph.voices = crate::playback::VoiceCount::new(5).map_err(anyhow::Error::msg)?;
    graph
        .cables
        .iter_mut()
        .find_map(|cable| cable.amount.as_mut())
        .context("Missing adjustable connection")?
        .value = 0.125;
    let high = graph.clone();
    let id = rack.session.devices[1].id;
    assert!(rack.session.move_device(id, 0));
    rack_file::save(&rack.session, &rack_path)?;
    let json: Value = document::read(&rack_path)?;
    assert_eq!(json["devices"][0]["patch"]["path"], "High.madpatch");
    assert!(json["devices"][0]["settings"].is_object());
    assert_eq!(json["devices"][1]["patch"]["path"], "Low.madpatch");
    assert!(json["devices"][1].get("settings").is_none());
    assert!(instrument_file::load(&instrument_path)?.graph == definition.graph);

    let moved = directory.path().join("Moved");
    fs::rename(folder, &moved)?;
    rack_file::open(&mut rack.session, &moved.join("Set.madrack"))?;
    assert_eq!(rack.session.instruments.len(), 1);
    assert!(rack.session.devices[0].diagram.graph == high);
    assert!(rack.session.devices[1].diagram.graph == low);
    assert_eq!(
        rack.session.devices[0]
            .patch
            .as_ref()
            .map(|patch| &patch.source),
        Some(&Source::File {
            path: moved.join("High.madpatch")
        })
    );
    assert_eq!(
        rack.session.devices[1]
            .patch
            .as_ref()
            .map(|patch| &patch.source),
        Some(&Source::File {
            path: moved.join("Low.madpatch")
        })
    );
    let frames = rack.audio_frame();
    let low_pitch = positive_crossings(&frames.devices[1])?;
    let high_pitch = positive_crossings(&frames.devices[0])?;
    assert!(
        low_pitch > 20 && high_pitch > low_pitch * 3,
        "{low_pitch}, {high_pitch}"
    );

    rack.session.use_instrument_defaults(0);
    assert!(rack.session.devices[0].diagram.graph == definition.graph);
    assert!(rack.session.devices[0].patch.is_none());
    assert!(rack.session.devices[1].diagram.graph == low);
    rack.session.load_patch(0, &moved.join("High.madpatch"))?;
    assert_ne!(rack.session.devices[0].diagram.graph.voices, high.voices);
    assert!(rack.session.devices[0].diagram.graph != low);
    let mut legacy_rack = json;
    legacy_rack["version"] = 3.into();
    legacy_rack["devices"][0]["patch"] = "High.madpatch".into();
    legacy_rack["devices"][1]["patch"] = "Low.madpatch".into();
    let legacy_file = moved.join("Legacy.madrack");
    document::write(&legacy_file, &legacy_rack)?;
    let old_patch = moved.join("Low.madpatch");
    let mut legacy_patch: Value = document::read(&old_patch)?;
    legacy_patch["version"] = 1.into();
    legacy_patch
        .as_object_mut()
        .context("Missing patch object")?
        .remove("instrument");
    document::write(&old_patch, &legacy_patch)?;
    rack_file::open(&mut rack.session, &legacy_file)?;
    assert!(rack.session.devices[0].diagram.graph == high);
    assert!(rack.session.devices[1].diagram.graph == low);
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn midi_learn_changes_one_patch_instance_without_changing_the_other() -> Result<()> {
    use crate::{
        application::midi::{ControlChange, ControlTarget},
        instrument::controls::Parameter,
    };
    let mut session = Session::default();
    session.add_example("Bass", examples::starter());
    session.add(0);
    let (filter, node) = session.devices[0]
        .diagram
        .nodes()
        .enumerate()
        .find_map(|(index, node)| {
            matches!(node.settings, ModuleSettings::Filter(_))
                .then(|| (index, node.title.to_owned()))
        })
        .context("Missing filter")?;
    let before = session.devices[0].diagram.graph.modules[filter];
    session.midi.bind(
        21,
        ControlTarget {
            device: session.devices[1].id,
            module: node,
            parameter: Parameter::Cutoff,
        },
    );
    session.apply_midi_control(ControlChange {
        number: 21,
        value: 15,
        presses: 0,
    });
    assert!(session.devices[0].diagram.graph.modules[filter] == before);
    assert!(session.instruments[0].diagram.graph.modules[filter] == before);
    let ModuleSettings::Filter(updated) = session.devices[1].diagram.graph.modules[filter] else {
        anyhow::bail!("MIDI touched a different module");
    };
    assert_eq!(updated.cutoff.to_bits(), (15.0_f32 / 127.0).to_bits());
    Ok(())
}

#[test]
fn an_invalid_or_missing_patch_leaves_the_live_slot_and_rack_intact() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let patch_path = directory.path().join("Saved.madpatch");
    let invalid_path = directory.path().join("Invalid.madpatch");
    let rack_path = directory.path().join("Set.madrack");
    let mut session = Session::default();
    session.add_example("Bass", examples::starter());
    export_and_load(&mut session, 0, &patch_path)?;
    let graph = session.devices[0].diagram.graph.clone();
    let mut invalid: Value = document::read(&patch_path)?;
    invalid["settings"]["voices"] = 0.into();
    document::write(&invalid_path, &invalid)?;
    assert!(session.load_patch(0, &invalid_path).is_err());
    assert!(session.devices[0].diagram.graph == graph);
    assert_eq!(
        session.devices[0].patch.as_ref().map(|patch| &patch.source),
        Some(&Source::File {
            path: patch_path.clone()
        })
    );
    let different = directory.path().join("Different.madpatch");
    patch_file::save(&examples::xm_voice(), &different)?;
    assert!(session.load_patch(0, &different).is_err());

    rack_file::save(&session, &rack_path)?;
    let unchanged = fs::read(&rack_path)?;
    fs::remove_file(patch_path)?;
    let selected = session.selected;
    let error = rack_file::open(&mut session, &rack_path)
        .err()
        .context("Missing patch was accepted")?;
    assert!(format!("{error:#}").contains("Saved.madpatch"));
    assert_eq!(session.selected, selected);
    assert!(session.devices[0].diagram.graph == graph);
    assert!(rack_file::save(&session, &rack_path).is_err());
    assert_eq!(fs::read(&rack_path)?, unchanged);
    Ok(())
}

#[test]
fn editing_the_faceplate_keeps_its_patches_and_legacy_racks_use_defaults() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let instrument_path = directory.path().join("Synth.madinstrument");
    let patch_path = directory.path().join("Lead.madpatch");
    let rack_path = directory.path().join("Legacy.madrack");
    instrument_file::save(&examples::starter(), &instrument_path)?;
    let mut session = Session::default();
    session.add_file(&instrument_path)?;
    rack_file::save(&session, &rack_path)?;
    let mut legacy: Value = document::read(&rack_path)?;
    legacy["version"] = 2.into();
    document::write(&rack_path, &legacy)?;
    rack_file::open(&mut session, &rack_path)?;
    assert!(session.devices[0].patch.is_none());
    assert!(session.devices[0].diagram.graph == session.instruments[0].diagram.graph);
    set_transpose(&mut session.devices[0].diagram, 7)?;
    let patched = session.devices[0].diagram.graph.clone();
    export_and_load(&mut session, 0, &patch_path)?;
    session.edit(0);
    let editor = session
        .editor
        .as_mut()
        .context("Missing instrument editor")?;
    editor.diagram.appearance.label = Some("Updated Synth".into());
    session.save(&instrument_path)?;
    assert_eq!(session.instruments[0].label(), "Updated Synth");
    assert!(session.devices[0].diagram.graph == patched);
    assert!(session.instruments[0].diagram.graph != patched);
    let saved = fs::read(&instrument_path)?;
    session.edit(0);
    let editor = session
        .editor
        .as_mut()
        .context("Missing instrument editor")?;
    editor.diagram.add_module(
        crate::instrument::ModuleKind::Noise,
        eframe::egui::Pos2::ZERO,
    );
    let error = session
        .save(&instrument_path)
        .err()
        .context("An incompatible edit was saved")?;
    assert!(error.to_string().contains("Use Instrument Defaults"));
    assert_eq!(fs::read(&instrument_path)?, saved);
    assert!(session.devices[0].diagram.graph == patched);
    Ok(())
}

#[test]
fn library_keeps_user_patches_with_their_instrument_after_rename_and_move() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let first = directory.path().join("First.madinstrument");
    let second = directory.path().join("Second.madinstrument");
    let user_root = directory.path().join("User");
    let mut session = Session::default();
    for path in [&first, &second] {
        session.editor.insert(super::Editor::default()).diagram = examples::starter();
        session.save(path)?;
    }
    session.add_file(&first)?;
    session.add_file(&second)?;
    session.patch_library = Library::at(&user_root);
    let owner = session.devices[0].diagram.patch_owner();
    assert_ne!(owner, session.devices[1].diagram.patch_owner());
    set_transpose(&mut session.devices[0].diagram, -12)?;
    // Existing library files used their filename as the title.
    let library = user_root.join(owner.to_string());
    fs::create_dir_all(&library)?;
    let saved = library.join("Night Shift.madpatch");
    patch_file::save(&session.devices[0].diagram, &saved)?;
    let user = PatchEntry {
        source: Source::User {
            key: "Night Shift".into(),
        },
        name: "Night Shift".into(),
    };
    session.load_patch_source(0, user.source.clone())?;
    let original = fs::read(&saved)?;
    assert!(session.create_user_patch(0, "Night Shift").is_err());
    assert!(session.create_user_patch(0, "../unexpected").is_err());
    assert_eq!(fs::read(&saved)?, original);
    assert_eq!(
        session.patch_library.entries(&session.devices[0].diagram)?,
        std::slice::from_ref(&user)
    );
    assert_eq!(
        session.patch_library.entries(&session.devices[1].diagram)?,
        [] as [PatchEntry; 0]
    );
    assert!(session.load_patch_source(1, user.source.clone()).is_err());
    let mismatch = session
        .load_patch(1, &saved)
        .err()
        .context("Wrong owner accepted")?;
    assert!(format!("{mismatch:#}").contains("different instrument"));
    assert!(session.devices[1].patch.is_none());

    session.edit(0);
    session
        .editor
        .as_mut()
        .context("Missing editor")?
        .diagram
        .appearance
        .label = Some("Studio Keys".into());
    session.save(&first)?;
    let moved = directory.path().join("Moved.madinstrument");
    fs::rename(first, &moved)?;
    session.add_file(&moved)?;
    assert_eq!(session.devices[2].diagram.patch_owner(), owner);
    assert_eq!(
        session.patch_library.entries(&session.devices[2].diagram)?,
        [user]
    );
    Ok(())
}

#[test]
fn factory_and_user_references_restore_from_their_own_stores() -> Result<()> {
    use crate::instrument::Prepared;
    let directory = tempfile::tempdir()?;
    let user_root = directory.path().join("User");
    let rack = directory.path().join("Set.madrack");
    let mut session = Session::default();
    session.add_example("2-XM", examples::xm_stack());
    session.add(0);
    session.patch_library = Library::at(&user_root);
    let entries = session.patch_library.entries(&session.devices[0].diagram)?;
    assert_eq!(entries.len(), 3);
    let factory = entries
        .iter()
        .find(|entry| entry.name == "Warm Pad")
        .context("Expected the bundled Warm Pad patch")?;
    session.load_patch_source(0, factory.source.clone())?;
    assert!(session.update_patch(0).is_err());
    assert!(
        !user_root.exists(),
        "Factory patches must read without creating a user store"
    );
    let factory_graph = session.devices[0].diagram.graph.clone();
    assert!(matches!(factory_graph.prepare(), Prepared::Keyboard(_)));

    set_transpose(&mut session.devices[1].diagram, 7)?;
    session.create_user_patch(1, "My Keys")?;
    session.update_patch(1)?;
    let user_graph = session.devices[1].diagram.graph.clone();
    rack_file::save(&session, &rack)?;
    let json: Value = document::read(&rack)?;
    assert_eq!(json["devices"][0]["patch"]["source"], "factory");
    assert_eq!(json["devices"][1]["patch"]["source"], "user");
    assert!(json["devices"][0]["patch"].get("path").is_none());
    assert!(json["devices"][1]["patch"].get("path").is_none());

    session.add(0);
    let user = session.devices[1]
        .patch
        .clone()
        .context("Missing user patch")?;
    session.load_patch_source(2, user.source.clone())?;
    set_transpose(&mut session.devices[2].diagram, 13)?;
    let unsaved = session.devices[2].diagram.graph.clone();
    assert!(session.rename_patch(0, "Factory rename").is_err());
    assert!(session.rename_patch(1, "../unexpected").is_err());
    session.rename_patch(2, "Renamed Keys")?;
    assert_eq!(
        session.devices[1]
            .patch
            .as_ref()
            .context("Missing patch")?
            .name,
        "Renamed Keys"
    );
    assert!(session.devices[2].diagram.graph == unsaved);
    assert!(session.create_user_patch(2, "renamed keys").is_err());
    assert_eq!(session.update_patch(1)?, "Renamed Keys");
    session.create_user_patch(2, "My Keys")?;
    assert_ne!(
        session.devices[2]
            .patch
            .as_ref()
            .context("Missing copy")?
            .source,
        user.source
    );

    let relocated = directory.path().join("Relocated User Library");
    fs::rename(&user_root, &relocated)?;
    let mut restored = Session::default();
    restored.add_example("Existing", examples::starter());
    restored.patch_library = Library::at(&relocated);
    rack_file::open(&mut restored, &rack)?;
    assert!(restored.devices[0].diagram.graph == factory_graph);
    assert!(restored.devices[1].diagram.graph == user_graph);
    assert_eq!(
        restored.devices[1].patch,
        Some(PatchEntry {
            name: "Renamed Keys".into(),
            source: user.source
        }),
    );
    Ok(())
}

#[test]
fn each_factory_bank_renders_three_playable_patches() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let library = Library::at(directory.path());
    for (definition, expected) in [
        (examples::xm_stack(), "Warm Pad"),
        (examples::pro_800(), "Soft Brass"),
        (examples::syncussion(), "Deep Kick"),
    ] {
        let entries = library.entries(&definition)?;
        let factory: Vec<_> = entries
            .into_iter()
            .filter(|entry| matches!(entry.source, Source::Factory { .. }))
            .collect();
        assert_eq!(factory.len(), 3);
        assert!(factory.iter().any(|entry| entry.name == expected));
        for patch in factory {
            let (diagram, _) = library.load(patch.source.clone(), &definition)?;
            let file = instrument_file::InstrumentFile::capture(&diagram)?;
            let instrument = crate::Instrument::from_json(&serde_json::to_vec(&file)?)?;
            let mut player = instrument.prepare(48_000)?;
            let note = diagram
                .graph
                .keyboard
                .active_pads()
                .map_or(60, |pads| pads[0]);
            player.note_on(note)?;
            let peak = (0..24_000)
                .flat_map(|_| player.render_frame())
                .map(f64::abs)
                .fold(0.0, f64::max);
            assert!((0.0005..=1.0).contains(&peak), "{} peak {peak}", patch.name);
        }
    }
    Ok(())
}

#[test]
fn a_portable_rack_keeps_the_named_patch_and_live_edits_without_its_source_files() -> Result<()> {
    use crate::sequencer::arrangement::Voice;

    let root = tempfile::tempdir()?;
    let original = root.path().join("Original");
    fs::create_dir(&original)?;
    let instrument_path = original.join("Voice.madinstrument");
    let patch_path = original.join("Half Time.madpatch");
    instrument_file::save(&examples::starter(), &instrument_path)?;
    let mut rack = Rack::default();
    rack.session.add_file(&instrument_path)?;
    set_transpose(&mut rack.session.devices[1].diagram, -12)?;
    export_and_load(&mut rack.session, 1, &patch_path)?;
    set_transpose(&mut rack.session.devices[1].diagram, -7)?;
    let original_graph = rack.session.devices[1].diagram.graph.clone();
    let target = rack.session.selected;
    let track = rack
        .session
        .add_track(Voice::Melodic, target)
        .context("Missing test track")?;
    track.banks[0][0].enabled = true;
    rack.session.arrangement.bpm = 111;

    let packed = root.path().join("Packed.madrack");
    rack_file::export_portable(&rack.session, &packed)?;
    let saved: Value = document::read(&packed)?;
    assert_eq!(saved["instruments"][1]["source"], "embedded");
    assert_eq!(saved["devices"][1]["patch"]["source"], "snapshot");
    fs::rename(&original, root.path().join("Offline"))?;

    let mut restored = Rack::default();
    rack_file::open(&mut restored.session, &packed)?;
    assert!(
        restored
            .session
            .instruments
            .iter()
            .all(|instrument| instrument.path.is_none())
    );
    assert_eq!(
        restored.session.devices[1]
            .patch
            .as_ref()
            .map(|patch| patch.name.as_str()),
        Some("Half Time")
    );
    assert!(restored.session.devices[1].diagram.graph == original_graph);
    assert_eq!(
        restored.session.selected,
        Some(restored.session.devices[1].id)
    );
    assert_eq!(
        restored.session.arrangement.tracks[0].destination,
        restored.session.selected
    );
    assert_eq!(restored.session.arrangement.bpm, 111);
    assert!(restored.session.arrangement.tracks[0].banks[0][0].enabled);

    let again = root.path().join("Resaved.madrack");
    rack_file::save(&restored.session, &again)?;
    rack_file::open(&mut restored.session, &again)?;
    assert!(restored.session.devices[1].diagram.graph == original_graph);
    Ok(())
}
