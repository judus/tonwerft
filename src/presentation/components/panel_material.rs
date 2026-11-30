//! Paint for the rack's coated metal plates.

use eframe::egui::{
    self, Color32, ColorImage, Id, Mesh, Painter, Rect, Shape, Stroke, TextureHandle, TextureId,
    TextureOptions, TextureWrapMode, epaint::Vertex,
};

const TILE_SIZE: usize = 128;
const TILE_POINTS: f32 = 96.0;
const EDGE_SHADE_PIXELS: f32 = 2.0;

#[derive(Clone)]
struct Grain(TextureHandle);

fn grain_texture(ctx: &egui::Context) -> TextureId {
    let cached = ctx.data(|data| data.get_temp::<Grain>(Id::NULL));
    if let Some(grain) = cached {
        return grain.0.id();
    }

    // A fixed seed keeps the fine grain stable while the rack is repainted.
    let mut seed = 0xa341_316c_u32;
    let pixels = (0..TILE_SIZE * TILE_SIZE)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let [first, second, ..] = seed.to_le_bytes();
            let shade = 222 + (first >> 4) + (second >> 4);
            Color32::from_rgba_unmultiplied(shade, shade, shade, 160)
        })
        .collect();
    let grain = ctx.load_texture(
        "Powder coat",
        ColorImage::new([TILE_SIZE; 2], pixels),
        TextureOptions {
            wrap_mode: TextureWrapMode::Repeat,
            ..TextureOptions::LINEAR
        },
    );
    let texture = grain.id();
    ctx.data_mut(|data| data.insert_temp(Id::NULL, Grain(grain)));
    texture
}

pub(in crate::presentation) fn paint(painter: &Painter, bounds: Rect, color: Color32) {
    paint_surface(painter, bounds, color, SideEdges::Beveled);
}

pub(in crate::presentation) fn paint_header(painter: &Painter, bounds: Rect, color: Color32) {
    paint_surface(painter, bounds, color, SideEdges::Flat);
}

#[derive(Clone, Copy)]
enum SideEdges {
    Beveled,
    Flat,
}

fn paint_surface(painter: &Painter, bounds: Rect, color: Color32, sides: SideEdges) {
    if !bounds.is_positive() || !bounds.intersects(painter.clip_rect()) {
        return;
    }
    let texture = grain_texture(painter.ctx());

    painter.rect_filled(bounds, 0, color);
    // The texture is shared. UVs use a fixed scale so wide plates keep the same grain.
    let u = bounds.width() / TILE_POINTS;
    let pixel = painter.pixels_per_point().recip();
    let edge_shade = (EDGE_SHADE_PIXELS * pixel).min(bounds.height() / 3.0);
    let light = color.lerp_to_gamma(Color32::WHITE, 0.055);
    let shade = color.lerp_to_gamma(Color32::BLACK, 0.085);
    let mut mesh = Mesh::with_texture(texture);
    for (y, color) in [
        (bounds.top(), light),
        (bounds.top() + edge_shade, color),
        (bounds.bottom() - edge_shade, color),
        (bounds.bottom(), shade),
    ] {
        let v = (y - bounds.top()) / TILE_POINTS;
        for (x, u) in [(bounds.left(), 0.0), (bounds.right(), u)] {
            mesh.vertices.push(Vertex {
                pos: egui::pos2(x, y),
                uv: egui::pos2(u, v),
                color,
            });
        }
    }
    for left in [0, 2, 4] {
        mesh.add_triangle(left, left + 1, left + 3);
        mesh.add_triangle(left, left + 3, left + 2);
    }
    painter.add(Shape::mesh(mesh));

    let edge = bounds.shrink(pixel * 0.5);
    if edge.is_positive() {
        let (highlight, shadow) = match sides {
            SideEdges::Beveled => (
                vec![edge.left_bottom(), edge.left_top(), edge.right_top()],
                vec![edge.left_bottom(), edge.right_bottom(), edge.right_top()],
            ),
            SideEdges::Flat => (
                vec![edge.left_top(), edge.right_top()],
                vec![edge.left_bottom(), edge.right_bottom()],
            ),
        };
        painter.add(Shape::line(
            highlight,
            Stroke::new(pixel, color.lerp_to_gamma(Color32::WHITE, 0.065)),
        ));
        painter.add(Shape::line(
            shadow,
            Stroke::new(pixel, color.lerp_to_gamma(Color32::BLACK, 0.30)),
        ));
    }
}

#[cfg(test)]
mod tests;
