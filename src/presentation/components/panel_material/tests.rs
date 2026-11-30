use anyhow::Context as _;
use eframe::egui::{self, Color32, Rect, Shape};

use super::paint;

#[test]
fn plates_share_the_grain_texture_across_frames_and_widths() -> anyhow::Result<()> {
    let context = egui::Context::default();
    let render = |width| {
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            for x in [10.0, 200.0] {
                paint(
                    ui.painter(),
                    Rect::from_min_size(egui::pos2(x, 10.0), egui::vec2(width, 70.0)),
                    Color32::DARK_GRAY,
                );
            }
        });
        let uploaded: Vec<_> = output.textures_delta.set.keys().copied().collect();
        output.textures_delta.clear();
        (output, uploaded)
    };
    let (first, uploaded) = render(80.0);
    let first_mesh = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) => Some(mesh),
            _ => None,
        })
        .context("Missing textured plate")?;
    let texture = first_mesh.texture_id;
    assert!(uploaded.contains(&texture));

    let (resized, uploaded) = render(160.0);
    assert!(!uploaded.contains(&texture));
    let meshes: Vec<_> = resized
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) => Some(mesh),
            _ => None,
        })
        .collect();
    assert_eq!(meshes.len(), 2);
    assert!(meshes.iter().all(|mesh| mesh.texture_id == texture));
    assert!(meshes[0].vertices[1].uv.x > first_mesh.vertices[1].uv.x);
    Ok(())
}

#[test]
fn plate_shading_is_confined_to_the_top_and_bottom_edges() -> anyhow::Result<()> {
    let context = egui::Context::default();
    let face = Color32::DARK_GRAY;
    let bounds = Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(60.0, 90.0));
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        paint(ui.painter(), bounds, face);
    });
    output.textures_delta.clear();
    let mesh = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) => Some(mesh),
            _ => None,
        })
        .context("Missing shaded plate")?;

    let [
        top,
        _,
        inside_top,
        inside_top_right,
        inside_bottom,
        inside_bottom_right,
        bottom,
        _,
    ] = mesh.vertices.as_slice()
    else {
        anyhow::bail!("The plate needs a flat center with a shaded band at each edge");
    };
    let pixels_per_point = output.pixels_per_point;
    let top_band = (inside_top.pos.y - top.pos.y) * pixels_per_point;
    let bottom_band = (bottom.pos.y - inside_bottom.pos.y) * pixels_per_point;
    assert!((top_band - 2.0).abs() < 0.01);
    assert!((bottom_band - 2.0).abs() < 0.01);
    assert!(top.color.r() > face.r());
    assert!(bottom.color.r() < face.r());
    assert_eq!(inside_top.color, face);
    assert_eq!(inside_top_right.color, face);
    assert_eq!(inside_bottom.color, face);
    assert_eq!(inside_bottom_right.color, face);
    Ok(())
}
