use anyhow::Context as _;
use eframe::egui::{self, Event, FullOutput, Modifiers, PointerButton, Pos2, Shape};

use super::{Finish, InputFrame, PlaybackRequest, Rack};
use crate::presentation::theme;

#[test]
fn opens_rack_from_path_and_reports_open_failures() -> anyhow::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Portable rack é.twf");
    let mut source = super::Session::default();
    source.add_example("Launch rack", super::examples::xm_stack());
    super::rack_file::export_portable(&source, &path)?;

    let mut rack = Rack::default();
    rack.open_rack(&path);
    let message = format!("Opened {}", path.display());
    assert_eq!(rack.status(), Some((message.as_str(), false)));

    let (output, _) = render(&mut rack, &egui::Context::default(), Vec::new());
    assert!(text_shape(&output, "LAUNCH RACK").is_some());

    rack.open_rack(&directory.path().join("Missing rack.twf"));
    let (message, is_error) = rack.status().context("Missing rack open status")?;
    assert!(is_error && message.contains("Missing rack.twf"));
    let (output, _) = render(&mut rack, &egui::Context::default(), Vec::new());
    assert!(text_shape(&output, "LAUNCH RACK").is_some());
    Ok(())
}

fn render(
    rack: &mut Rack,
    context: &egui::Context,
    events: Vec<Event>,
) -> (FullOutput, InputFrame) {
    render_at(rack, context, events, None)
}

fn render_at(
    rack: &mut Rack,
    context: &egui::Context,
    events: Vec<Event>,
    time: Option<f64>,
) -> (FullOutput, InputFrame) {
    render_at_width(rack, context, events, time, 700.0)
}

fn render_at_width(
    rack: &mut Rack,
    context: &egui::Context,
    events: Vec<Event>,
    time: Option<f64>,
    width: f32,
) -> (FullOutput, InputFrame) {
    let mut playback = InputFrame::default();
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(width, 6800.0),
            )),
            events,
            time,
            ..Default::default()
        },
        |ui| {
            playback = rack.show(
                ui,
                Finish::default(),
                super::Playheads::default(),
                &super::Meters::default(),
            );
        },
    );
    output.textures_delta.clear();
    (output, playback)
}

fn text_shape<'a>(output: &'a FullOutput, label: &str) -> Option<&'a egui::epaint::TextShape> {
    output.shapes.iter().find_map(|shape| match &shape.shape {
        Shape::Text(text) if text.galley.text() == label => Some(text),
        _ => None,
    })
}

fn label_position(output: &FullOutput, label: &str) -> Option<Pos2> {
    text_shape(output, label).map(|text| text.pos + text.galley.size() * 0.5)
}

fn header_buttons(output: &FullOutput, bar: egui::Rect) -> Vec<egui::Rect> {
    let mut buttons: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Vec(shapes) => match shapes.first() {
                Some(Shape::Rect(shape)) if bar.contains_rect(shape.rect) => Some(shape.rect),
                _ => None,
            },
            _ => None,
        })
        .collect();
    buttons.sort_by(|left, right| left.left().total_cmp(&right.left()));
    buttons
}

fn click(rack: &mut Rack, context: &egui::Context, pos: Pos2) {
    render(rack, context, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        render(
            rack,
            context,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
}

fn header_bar<'a>(
    output: &'a FullOutput,
    title: &str,
) -> anyhow::Result<&'a egui::epaint::RectShape> {
    let title_center = label_position(output, title).context("Missing instrument title")?;
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Rect(rect)
                if rect.fill != theme::PANEL
                    && rect.fill != egui::Color32::TRANSPARENT
                    && rect.rect.contains(title_center)
                    && (rect.rect.height() - 42.0).abs() < 0.1 =>
            {
                Some(rect)
            }
            _ => None,
        })
        .context("Missing header bar")
}

fn check_header_centerline(output: &FullOutput) -> anyhow::Result<egui::Rect> {
    let title = text_shape(output, "2-XM").context("Missing instrument title")?;
    let title_center = title.pos + title.galley.mesh_bounds.center().to_vec2();
    let bar = header_bar(output, "2-XM")?.rect;
    let frame = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Rect(rect) if rect.fill == theme::PANEL && rect.rect.contains_rect(bar) => {
                Some(rect.rect)
            }
            _ => None,
        })
        .context("Missing instrument frame")?;
    let buttons = header_buttons(output, bar);
    assert_eq!(buttons.len(), 5);
    let center = bar.center().y;
    assert!((title_center.y - center).abs() <= 0.5);
    assert!(
        buttons
            .iter()
            .all(|rect| (rect.center().y - center).abs() <= 0.5)
    );
    for x in [
        f32::midpoint(frame.left(), bar.left()),
        f32::midpoint(frame.right(), bar.right()),
    ] {
        let expected = egui::pos2(x, center);
        assert!(
            output.shapes.iter().any(|shape| matches!(
                &shape.shape,
                Shape::Circle(hole) if hole.fill == theme::WORKSPACE
                    && hole.center.distance(expected) <= 0.5
            )),
            "Missing centered mounting hole at {expected:?}"
        );
    }
    Ok(bar)
}

#[test]
fn collapsing_a_rack_frame_hides_the_modules_and_keeps_its_keyboard_route() -> anyhow::Result<()> {
    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    let (expanded, playback) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&expanded, "Layer 1").is_some());
    let expanded_header = check_header_centerline(&expanded)?;
    let device = playback.keyboard.context("Missing active instrument")?;
    let bar_target = expanded_header.left_center() + egui::vec2(145.0, 0.0);
    click(&mut rack, &context, bar_target);
    assert!(!rack.collapsed_devices.contains(&device));
    click(&mut rack, &context, bar_target);

    let (collapsed, playback) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&collapsed, "Layer 1").is_none());
    let collapsed_header = check_header_centerline(&collapsed)?;
    assert_eq!(expanded_header, collapsed_header);
    assert!(
        collapsed.shapes.iter().any(|shape| matches!(
            &shape.shape,
            Shape::LineSegment { points, stroke } if stroke.width >= 2.0
                && points[0].distance(collapsed_header.left_bottom()) < 0.1
                && points[1].distance(collapsed_header.right_bottom()) < 0.1
        )),
        "The collapsed header needs a divider above its bottom lip"
    );
    assert_eq!(playback.keyboard, Some(device));
    assert!(playback.devices.iter().any(|entry| {
        entry.id == device && matches!(entry.request, Some(PlaybackRequest::Live(..)))
    }));
    Ok(())
}

#[test]
fn only_the_keyboard_button_changes_the_target_without_retinting_the_headers() -> anyhow::Result<()>
{
    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    rack.session.add_example("Bass", super::examples::starter());
    rack.session
        .add_example("Sequence", super::examples::sequencer());
    let first = rack.session.devices[0].id;
    let bass = rack.session.devices[1].id;
    rack.session.selected = Some(first);
    rack.session.instruments[1].diagram.appearance.color = Some([30, 180, 225]);
    rack.collapsed_devices
        .extend(rack.session.devices.iter().map(|device| device.id));

    let (before, playback) = render(&mut rack, &context, Vec::new());
    assert_eq!(playback.keyboard, Some(first));
    let bass_bar = header_bar(&before, "BASS")?;
    let sequence_bar = header_bar(&before, "SEQUENCE")?;
    assert_eq!(header_buttons(&before, sequence_bar.rect).len(), 4);
    let bass_title = label_position(&before, "BASS").context("Missing bass header title")?;
    click(&mut rack, &context, bass_title);
    assert_eq!(rack.session.selected, Some(first));
    assert!(rack.collapsed_devices.contains(&bass));
    click(&mut rack, &context, bass_title);
    assert_eq!(rack.session.selected, Some(first));
    assert!(!rack.collapsed_devices.contains(&bass));

    let buttons = header_buttons(&before, bass_bar.rect);
    let [.., keyboard, _, _] = buttons.as_slice() else {
        anyhow::bail!("Missing keyboard target button");
    };
    click(&mut rack, &context, keyboard.center());
    let (after, playback) = render(&mut rack, &context, Vec::new());
    assert_eq!(playback.keyboard, Some(bass));
    #[cfg(target_os = "linux")]
    assert_eq!(playback.midi_target, Some(bass));
    for name in ["2-XM", "BASS"] {
        assert_eq!(
            header_bar(&before, name)?.fill,
            header_bar(&after, name)?.fill
        );
    }
    Ok(())
}

#[test]
fn the_collapsed_keyboard_keeps_computer_key_releases_and_routing() -> anyhow::Result<()> {
    use super::{Edge, Note, NoteSource};

    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    let device = rack.session.devices[0].id;
    let c4 = Note::new(60).map_err(anyhow::Error::msg)?;
    let event = |pressed| Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };

    render(&mut rack, &context, Vec::new());
    let (expanded, playing) = render(&mut rack, &context, vec![event(true)]);
    let title = "KEYBOARD · 2-XM";
    let open_bar = header_bar(&expanded, title)?.rect;
    assert_eq!(playing.notes, [(NoteSource::Keys, Edge::press(c4))]);
    click(&mut rack, &context, open_bar.center());
    assert!(!rack.keyboard_collapsed);
    click(&mut rack, &context, open_bar.center());

    let (collapsed, released) = render(&mut rack, &context, vec![event(false)]);
    let closed_bar = header_bar(&collapsed, title)?.rect;
    assert!(closed_bar.top() > open_bar.top());
    assert!(label_position(&collapsed, "Performance").is_none());
    assert_eq!(released.keyboard, Some(device));
    assert_eq!(released.notes, [(NoteSource::Keys, Edge::Off(c4))]);
    let after_double_click = context.input(|input| input.time) + 0.5;
    let (_, playing_hidden) = render_at(
        &mut rack,
        &context,
        vec![event(true)],
        Some(after_double_click),
    );
    assert_eq!(playing_hidden.notes, [(NoteSource::Keys, Edge::press(c4))]);
    click(&mut rack, &context, closed_bar.center());
    click(&mut rack, &context, closed_bar.center());

    let (reopened, released) = render(&mut rack, &context, vec![event(false)]);
    assert_eq!(header_bar(&reopened, title)?.rect, open_bar);
    assert!(label_position(&reopened, "Performance").is_some());
    assert_eq!(released.notes, [(NoteSource::Keys, Edge::Off(c4))]);
    Ok(())
}

#[test]
fn editor_uses_the_rack_keybed_and_keeps_the_draft_as_its_target() -> anyhow::Result<()> {
    use super::{DRAFT_DEVICE, Edge, Note, NoteSource};

    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    let (in_rack, _) = render(&mut rack, &context, Vec::new());
    let rack_keyboard = header_bar(&in_rack, "KEYBOARD · 2-XM")?.rect;
    let upper_c = label_position(&in_rack, "C5").context("Missing the third octave in the rack")?;

    rack.session.edit(0);
    let (editing, playing) = render(
        &mut rack,
        &context,
        vec![Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert_eq!(
        header_bar(&editing, "KEYBOARD · INSTRUMENT DRAFT")?.rect,
        rack_keyboard
    );
    assert_eq!(label_position(&editing, "C5"), Some(upper_c));
    assert_eq!(playing.keyboard, Some(DRAFT_DEVICE));
    assert_eq!(
        playing.notes,
        [(
            NoteSource::Keys,
            Edge::press(Note::new(60).map_err(anyhow::Error::msg)?)
        )],
    );
    Ok(())
}

#[test]
fn editor_toolbar_switches_views_and_keeps_the_unsaved_changes_prompt() -> anyhow::Result<()> {
    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    rack.session.edit(0);
    let (modules, _) = render(&mut rack, &context, Vec::new());
    let toolbar = header_bar(&modules, "2-XM")?.rect;
    let buttons = header_buttons(&modules, toolbar);
    let [toggle, _save, close] = buttons.as_slice() else {
        anyhow::bail!("Missing editor toolbar icons");
    };
    assert!(label_position(&modules, "Module").is_some());
    assert!(label_position(&modules, "Note value").is_none());
    let canvas_hint = "Wheel to zoom · middle-drag to pan · drag empty space to select";
    assert!(label_position(&modules, canvas_hint).is_some());

    click(&mut rack, &context, toggle.center());
    let (front_panel, _) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&front_panel, "Layer 1").is_some());
    assert!(label_position(&front_panel, canvas_hint).is_none());
    assert!(label_position(&front_panel, "Module").is_some());
    let editor = rack
        .session
        .editor
        .as_mut()
        .context("Missing instrument draft")?;
    editor.diagram.appearance.label = Some("Draft Label".into());
    click(&mut rack, &context, close.center());
    let (prompt, _) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&prompt, "Discard unsaved instrument changes?").is_some());

    let keep = label_position(&prompt, "Keep Editing").context("Missing Keep Editing action")?;
    click(&mut rack, &context, keep);
    assert!(rack.editing());
    assert!(!rack.confirm_discard);
    Ok(())
}

#[test]
fn editor_shows_selected_cable_amount_in_the_inspector() -> anyhow::Result<()> {
    use super::super::model::Selection;

    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    rack.session.edit(0);
    let editor = rack
        .session
        .editor
        .as_mut()
        .context("Missing instrument draft")?;
    let cable = editor
        .diagram
        .graph
        .cables
        .iter()
        .position(|cable| cable.amount.is_some())
        .context("Missing a modulation cable in 2-XM")?;
    editor.diagram.selected = Some(Selection::Cable(cable));

    let (view, _) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&view, "Instrument").is_some());
    assert!(label_position(&view, "Cable").is_some());
    assert!(label_position(&view, "Cable amount").is_some());
    assert!(label_position(&view, "Note value").is_none());
    Ok(())
}

#[test]
fn clicking_the_patch_display_browses_and_loads_the_instruments_factory_patch() -> anyhow::Result<()>
{
    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    let directory = tempfile::tempdir()?;
    rack.session.patch_library = super::patch_library::Library::at(directory.path());
    let (output, _) = render(&mut rack, &context, Vec::new());
    let display =
        label_position(&output, "PATCH  Instrument defaults").context("Missing patch display")?;
    click(&mut rack, &context, display);
    let (browser, _) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&browser, "Factory").is_some());
    assert!(label_position(&browser, "User").is_some());
    let pad = label_position(&browser, "Warm Pad").context("Missing factory patch")?;
    click(&mut rack, &context, pad);
    let (loaded, _) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&loaded, "PATCH  Warm Pad").is_some());
    Ok(())
}

#[test]
fn patch_strip_renames_inline_and_resets_to_the_authored_sound() -> anyhow::Result<()> {
    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    let directory = tempfile::tempdir()?;
    rack.session.patch_library = super::patch_library::Library::at(directory.path());
    rack.session.devices[0].diagram.graph.voices =
        crate::playback::VoiceCount::new(3).map_err(anyhow::Error::msg)?;
    rack.session.create_user_patch(0, "Lead")?;
    let (output, _) = render(&mut rack, &context, Vec::new());
    let header = header_bar(&output, "2-XM")?.rect;
    let buttons = header_buttons(&output, header);
    let [rename, reset, ..] = buttons.as_slice() else {
        anyhow::bail!("Missing patch strip buttons");
    };
    click(&mut rack, &context, rename.center());
    render(&mut rack, &context, vec![Event::Text("Glass Keys".into())]);
    render(
        &mut rack,
        &context,
        vec![Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    let (renamed, _) = render(&mut rack, &context, Vec::new());
    let display = label_position(&renamed, "PATCH  Glass Keys").context("Missing renamed patch")?;
    click(&mut rack, &context, display);
    let (browser, _) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&browser, "Glass Keys").is_some());
    click(&mut rack, &context, display);

    click(&mut rack, &context, reset.center());
    assert!(rack.session.devices[0].patch.is_none());
    assert!(rack.session.devices[0].diagram.graph == rack.session.instruments[0].diagram.graph);
    Ok(())
}

#[test]
fn rack_header_power_and_settings_menu_control_the_instrument() -> anyhow::Result<()> {
    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    let directory = tempfile::tempdir()?;
    rack.session.devices[0].diagram.graph.voices =
        crate::playback::VoiceCount::new(3).map_err(anyhow::Error::msg)?;
    rack.session.patch_library = super::patch_library::Library::at(directory.path());
    rack.session.create_user_patch(0, "Lead")?;
    let (expanded, _) = render(&mut rack, &context, Vec::new());
    let header = check_header_centerline(&expanded)?;
    let patch_name = label_position(&expanded, "PATCH  Lead").context("Missing patch readout")?;
    let screen = Finish::default().device().screen;
    assert!(expanded.shapes.iter().any(|shape| matches!(
        &shape.shape,
        Shape::Rect(rect) if rect.fill == screen && rect.rect.contains(patch_name)
            && header.contains_rect(rect.rect)
    )));
    let buttons = header_buttons(&expanded, header);
    let [.., power, settings] = buttons.as_slice() else {
        anyhow::bail!("Missing power and settings buttons");
    };

    click(&mut rack, &context, power.center());
    assert!(!rack.session.devices[0].powered);
    assert!(rack.collapsed_devices.is_empty());

    click(&mut rack, &context, settings.center());
    let (menu, _) = render(&mut rack, &context, Vec::new());
    for label in ["Open Patch File…", "Save Patch", "Save Patch As…"] {
        assert!(label_position(&menu, label).is_some());
    }
    let collapse = label_position(&menu, "Collapse Instrument").context("Missing menu collapse")?;
    click(&mut rack, &context, collapse);
    assert!(rack.collapsed_devices.contains(&rack.session.devices[0].id));
    let (collapsed, _) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&collapsed, "PATCH  Lead").is_some());

    click(&mut rack, &context, settings.center());
    let (menu, _) = render(&mut rack, &context, Vec::new());
    let expand = label_position(&menu, "Expand Instrument").context("Missing menu expand")?;
    click(&mut rack, &context, expand);
    assert!(rack.collapsed_devices.is_empty());

    click(&mut rack, &context, settings.center());
    let (menu, _) = render(&mut rack, &context, Vec::new());
    let edit = label_position(&menu, "Edit Instrument…").context("Missing menu edit")?;
    click(&mut rack, &context, edit);
    assert!(rack.editing());
    Ok(())
}

#[test]
fn the_tinted_header_and_lip_align_with_the_faceplate_inside_neutral_rails() -> anyhow::Result<()> {
    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    let appearance = &mut rack.session.instruments[0].diagram.appearance;
    appearance.label = Some("Stage Bass".into());
    let tint = Some([30, 180, 225]);
    appearance.color = tint;
    let (output, _) = render(&mut rack, &context, Vec::new());

    let title = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text() == "STAGE BASS" => Some(text),
            _ => None,
        })
        .context("Missing uppercase instrument title")?;
    let title_style = &title.galley.job.sections[0].format;
    assert_eq!(title_style.color, egui::Color32::WHITE);
    assert_eq!(title_style.font_id, theme::instrument_title_font());
    let center = title.pos + title.galley.size() * 0.5;
    let rectangles = || {
        output.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Rect(rect) => Some(rect),
            _ => None,
        })
    };
    let header = rectangles()
        .find(|rect| rect.rect.contains(center) && (rect.rect.height() - 42.0).abs() < 0.1)
        .context("Missing title bar surface")?;
    let frame = rectangles()
        .find(|rect| rect.fill == theme::PANEL && rect.rect.contains_rect(header.rect))
        .context("Missing neutral instrument frame")?;
    let lip = rectangles()
        .find(|rect| {
            rect.rect.x_range() == header.rect.x_range()
                && rect.rect.top() > header.rect.bottom()
                && frame.rect.contains_rect(rect.rect)
                && (rect.rect.height() - 6.0).abs() < 0.1
        })
        .context("Missing bottom lip")?;
    let section_title = label_position(&output, "Layer 1").context("Missing faceplate section")?;
    let section_header = rectangles()
        .find(|rect| rect.rect.contains(section_title) && (rect.rect.height() - 28.0).abs() < 0.1)
        .context("Missing faceplate section header surface")?;
    assert_eq!(header.rect.x_range(), section_header.rect.x_range());
    assert_eq!(header.fill, lip.fill);
    assert_ne!(
        header.fill,
        Finish::default().device().tinted(tint).plate[0]
    );
    assert_ne!(header.fill, section_header.fill);
    assert_ne!(header.fill, theme::PANEL);
    let tray = rectangles()
        .find(|rect| {
            (rect.rect.top() - header.rect.bottom()).abs() < 0.1
                && (rect.rect.bottom() - lip.rect.top()).abs() < 0.1
                && rect.rect.contains_rect(section_header.rect)
        })
        .context("Missing module tray")?;
    let [red, green, blue, _] = tray.fill.to_array();
    assert_eq!([green, blue], [red; 2]);
    assert_eq!(
        tray.fill,
        super::rack_panel::instrument_tray(Finish::default())
    );
    let gap = super::rack_panel::GAP;
    for bar in [header.rect, lip.rect] {
        for side in [
            egui::Rangef::new(bar.left() - gap, bar.left()),
            egui::Rangef::new(bar.right(), bar.right() + gap),
        ] {
            assert!(side.min > frame.rect.left() && side.max < frame.rect.right());
            let bounds = egui::Rect::from_x_y_ranges(side, bar.y_range());
            assert!(
                rectangles().any(|rect| rect.fill == tray.fill && rect.rect == bounds),
                "Missing module-colored side gap at {bounds:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn rack_rails_reach_the_viewport_and_use_the_faceplate_gap() -> anyhow::Result<()> {
    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    rack.session.add_example("Bass", super::examples::starter());
    rack.collapsed_devices
        .extend(rack.session.devices.iter().map(|device| device.id));
    let (output, _) = render(&mut rack, &context, Vec::new());
    let frame = |name| {
        let header = header_bar(&output, name)?;
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Rect(rect)
                    if rect.fill == theme::PANEL && rect.rect.contains_rect(header.rect) =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .context("Missing rack frame")
    };

    let top = frame("2-XM")?;
    let bottom = frame("BASS")?;
    let keyboard = frame("KEYBOARD · BASS")?;
    assert_eq!(top.x_range(), egui::Rangef::new(0.0, 700.0));
    assert_eq!(top.x_range(), bottom.x_range());
    assert_eq!(top.x_range(), keyboard.x_range());
    assert_eq!(
        header_bar(&output, "2-XM")?.rect.x_range(),
        header_bar(&output, "KEYBOARD · BASS")?.rect.x_range()
    );
    assert!((bottom.top() - top.bottom() - super::rack_panel::GAP).abs() < 0.1);
    Ok(())
}

#[test]
fn rack_effects_pair_when_wide_and_stack_when_narrow() -> anyhow::Result<()> {
    use crate::effects::Kind;

    for [first, second] in [
        [Kind::Delay, Kind::Reverb],
        [Kind::Chorus, Kind::Compressor],
    ] {
        let mut rack = Rack::default();
        rack.session.remove(0);
        for kind in [first, second] {
            rack.session.add_effect(kind, None);
        }
        let title = |kind| super::super::effect_panel::title(kind).to_uppercase();
        let context = egui::Context::default();
        let (wide, _) = render_at_width(&mut rack, &context, vec![], None, 1000.0);
        let left = header_bar(&wide, &title(first))?.rect;
        let right = header_bar(&wide, &title(second))?.rect;
        assert!((left.top() - right.top()).abs() < 0.1);
        assert!(left.right() < right.left());
        assert!((left.width() - right.width()).abs() < 0.1);

        let (narrow, _) = render_at_width(&mut rack, &context, vec![], None, 600.0);
        let top = header_bar(&narrow, &title(first))?.rect;
        let bottom = header_bar(&narrow, &title(second))?.rect;
        assert!(top.bottom() < bottom.top());
        assert!((top.left() - bottom.left()).abs() < 0.1);
    }
    Ok(())
}

#[test]
fn loading_a_rack_recalls_effect_controls_power_and_routing_after_reordering() -> anyhow::Result<()>
{
    use crate::{effects::Kind, playback::rack::effects::Target};

    for [channel_effect, master_effect] in [
        [Kind::Delay, Kind::Reverb],
        [Kind::Chorus, Kind::Compressor],
    ] {
        let mut rack = Rack::default();
        let original = rack.session.devices[0].id;
        rack.session.add_example("Bass", super::examples::starter());
        rack.session
            .add_effect(channel_effect, Some(Target::Channel(original)));
        rack.session.add_effect(master_effect, Some(Target::Master));
        rack.session.effects[0].settings.knobs[2] = 0.63;
        rack.session.effects[1].powered = false;
        assert!(rack.session.move_device(original, 2));

        let dir = tempfile::tempdir()?;
        let file = dir.path().join("Effects.twf");
        super::rack_file::save(&rack.session, &file)?;
        let mut restored = Rack::default();
        super::rack_file::open(&mut restored.session, &file)?;
        let second = restored.session.devices[1].id;
        assert_ne!(second, original);
        assert_eq!(
            restored.session.effects[0].target,
            Some(Target::Channel(second))
        );
        assert_eq!(
            restored.session.effects[0].settings,
            rack.session.effects[0].settings
        );
        assert!(restored.session.effects[0].powered);
        assert_eq!(restored.session.effects[1].target, Some(Target::Master));
        assert!(!restored.session.effects[1].powered);
        let frame = restored.audio_frame();
        assert_eq!(frame.inserts.len(), 2);
        assert_eq!(frame.inserts[0].target, Target::Channel(second));
        assert_eq!(frame.inserts[1].target, Target::Master);
        restored.session.remove(1);
        assert_eq!(restored.session.effects[0].target, None);
        assert_eq!(restored.audio_frame().inserts.len(), 1);
    }
    Ok(())
}

#[test]
fn arrangement_recalls_after_rack_reorder_and_rejects_invalid_targets() -> anyhow::Result<()> {
    use crate::sequencer::arrangement::{Bank, Voice};

    let mut rack = Rack::default();
    let live = rack.session.selected;
    rack.session.add_transport_demo();
    assert_eq!(rack.session.selected, live);
    assert_eq!(rack.session.arrangement.tracks.len(), 3);
    let drum = rack.session.arrangement.tracks[0]
        .destination
        .context("No drum destination")?;
    assert!(rack.session.move_device(drum, 0));
    let bass = rack.session.arrangement.tracks[2]
        .destination
        .context("No bass destination")?;
    rack.session.arrangement.bpm = 123;
    rack.session.arrangement.tracks[2].chain = vec![Bank::B, Bank::A];
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Transport.twf");
    super::rack_file::save(&rack.session, &path)?;
    let mut restored = Rack::default();
    super::rack_file::open(&mut restored.session, &path)?;
    assert_eq!(restored.session.arrangement.bpm, 123);
    assert_eq!(
        restored.session.arrangement.tracks[2].chain,
        vec![Bank::B, Bank::A]
    );
    assert_eq!(
        restored.session.arrangement.tracks[1].voice,
        Voice::Drum { note: 38 }
    );
    assert_eq!(
        restored.session.arrangement.tracks[1].destination,
        Some(restored.session.devices[0].id)
    );
    let bass_position = rack
        .session
        .devices
        .iter()
        .position(|device| device.id == bass)
        .context("Missing bass slot")?;
    assert_eq!(
        restored.session.arrangement.tracks[2].destination,
        Some(restored.session.devices[bass_position].id)
    );

    let mut json: serde_json::Value = super::super::document::read(&path)?;
    json["arrangement"]["tracks"][0]["destination"] = 999.into();
    super::super::document::write(&path, &json)?;
    let before = restored.session.arrangement.clone();
    assert!(super::rack_file::open(&mut restored.session, &path).is_err());
    assert_eq!(restored.session.arrangement, before);
    Ok(())
}

#[test]
fn the_transport_demo_exports_a_playable_stereo_wav_with_its_return() -> anyhow::Result<()> {
    use crate::{
        effects::Kind,
        playback::rack::effects::Target,
        rack_export::{self, Range},
    };

    let mut rack = Rack::default();
    rack.session.add_transport_demo();
    rack.session.devices[1].mix.send = 0.61;
    rack.session.return_level = 0.75;
    rack.session.add_effect(Kind::Delay, Some(Target::Return));
    let directory = tempfile::tempdir()?;
    let project = directory.path().join("Demo.twf");
    super::rack_file::export_portable(&rack.session, &project)?;
    super::rack_file::open(&mut rack.session, &project)?;
    assert_eq!(rack.session.effects[0].target, Some(Target::Return));
    assert!((rack.session.devices[1].mix.send - 0.61).abs() < f64::EPSILON);
    assert!((rack.session.return_level - 0.75).abs() < f64::EPSILON);
    let path = directory.path().join("Mix.wav");
    rack_export::write(&path, rack.audio_frame(), Range { bars: 1, tail: 1 })?;
    let wav = std::fs::read(path)?;
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[22..24], &2_u16.to_le_bytes());
    assert_eq!(&wav[24..28], &48_000_u32.to_le_bytes());
    assert_eq!(wav.len(), 44 + 4 * 144_000);
    assert!(
        wav[44..44 + 4 * 96000]
            .as_chunks::<2>()
            .0
            .iter()
            .any(|pair| *pair != [0, 0])
    );
    assert!(
        wav[44 + 4 * 96000..]
            .as_chunks::<2>()
            .0
            .iter()
            .any(|pair| *pair != [0, 0])
    );
    Ok(())
}
