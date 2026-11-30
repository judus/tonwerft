use anyhow::Context as _;
use eframe::egui::{self, Event, FullOutput, Modifiers, PointerButton, Pos2, Shape};

use super::{Finish, InputFrame, PlaybackRequest, Rack};
use crate::presentation::theme;

fn render(
    rack: &mut Rack,
    context: &egui::Context,
    events: Vec<Event>,
) -> (FullOutput, InputFrame) {
    let mut playback = InputFrame::default();
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(700.0, 6800.0),
            )),
            events,
            ..Default::default()
        },
        |ui| playback = rack.show(ui, Finish::default(), None, [0.0; 2]),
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

fn check_header_centerline(output: &FullOutput) -> anyhow::Result<egui::Rect> {
    let title = text_shape(output, "2-XM").context("Missing instrument title")?;
    let title_center = title.pos + title.galley.mesh_bounds.center().to_vec2();
    let rectangles = || {
        output.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Rect(rect) => Some(rect),
            _ => None,
        })
    };
    let bar = rectangles()
        .find(|shape| {
            shape.fill != theme::PANEL
                && shape.fill != egui::Color32::TRANSPARENT
                && shape.rect.contains(title_center)
                && (shape.rect.height() - 42.0).abs() < 0.1
        })
        .context("Missing header bar")?
        .rect;
    let frame = rectangles()
        .find(|shape| shape.fill == theme::PANEL && shape.rect.contains_rect(bar))
        .context("Missing instrument frame")?
        .rect;
    let power = label_position(output, "Power On").context("Missing power button label")?;
    let button = rectangles()
        .map(|shape| shape.rect)
        .find(|rect| {
            rect.contains(power) && bar.contains_rect(*rect) && rect.height() < bar.height()
        })
        .context("Missing power button")?;
    let center = bar.center().y;
    assert!((title_center.y - center).abs() <= 0.5);
    assert!((button.center().y - center).abs() <= 0.5);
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
    let collapse = label_position(&expanded, "−").context("Missing collapse button")?;
    render(&mut rack, &context, vec![Event::PointerMoved(collapse)]);
    for pressed in [true, false] {
        render(
            &mut rack,
            &context,
            vec![Event::PointerButton {
                pos: collapse,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }

    let (collapsed, playback) = render(&mut rack, &context, Vec::new());
    assert!(label_position(&collapsed, "Layer 1").is_none());
    assert!(label_position(&collapsed, "+").is_some());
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
fn the_tinted_header_and_lip_align_with_the_faceplate_inside_neutral_rails() -> anyhow::Result<()> {
    let context = egui::Context::default();
    theme::configure(&context);
    let mut rack = Rack::default();
    let appearance = &mut rack.session.instruments[0].diagram.appearance;
    appearance.label = Some("Stage Bass".into());
    appearance.color = Some([30, 180, 225]);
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
    let lip = rectangles()
        .find(|rect| {
            rect.rect.x_range() == header.rect.x_range()
                && rect.rect.top() > header.rect.bottom()
                && (rect.rect.height() - 6.0).abs() < 0.1
        })
        .context("Missing bottom lip")?;
    let section_title = label_position(&output, "Layer 1").context("Missing faceplate section")?;
    let section_header = rectangles()
        .find(|rect| rect.rect.contains(section_title) && (rect.rect.height() - 28.0).abs() < 0.1)
        .context("Missing faceplate section header surface")?;
    assert_eq!(header.rect.x_range(), section_header.rect.x_range());
    assert_eq!(header.fill, lip.fill);
    assert_ne!(header.fill, theme::PANEL);
    let frame = rectangles()
        .find(|rect| {
            rect.fill == theme::PANEL
                && rect.rect.contains_rect(header.rect)
                && rect.rect.contains_rect(lip.rect)
        })
        .context("Missing neutral instrument frame")?;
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
        let center = label_position(&output, name).context("Missing instrument label")?;
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Rect(rect)
                    if rect.fill == theme::PANEL
                        && rect.rect.contains(center)
                        && (rect.rect.height() - 48.0).abs() < 0.1 =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .context("Missing instrument frame")
    };

    let top = frame("2-XM")?;
    let bottom = frame("BASS")?;
    assert_eq!(top.x_range(), egui::Rangef::new(0.0, 700.0));
    assert_eq!(top.x_range(), bottom.x_range());
    assert!((bottom.top() - top.bottom() - super::rack_panel::GAP).abs() < 0.1);
    Ok(())
}
