//! Real-text panel frames without a GPU: a small software painter for egui output.
//!
//! `cargo test -p occluview-app panel_frames -- --ignored` writes PNGs to
//! `target/panel-frames`, for reviewing tool windows at any language and size.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "Review frames rasterize small fixed fixtures."
)]

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui;
use resvg::tiny_skia;

/// Pixels per point of a review frame.
const SCALE: f32 = 2.0;

struct Texture {
    size: [usize; 2],
    pixels: Vec<egui::Color32>,
}

impl Texture {
    #[allow(
        clippy::many_single_char_names,
        reason = "the four corners of a bilinear sample"
    )]
    fn sample(&self, uv: egui::Pos2) -> [f32; 4] {
        let [width, height] = self.size;
        let x = (uv.x * width as f32 - 0.5).clamp(0.0, width as f32 - 1.0);
        let y = (uv.y * height as f32 - 0.5).clamp(0.0, height as f32 - 1.0);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let at = |px: usize, py: usize| self.pixels[py * width + px].to_array().map(f32::from);
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * tx;
            let bottom = c[i] + (d[i] - c[i]) * tx;
            top + (bottom - top) * ty
        })
    }
}

fn apply_textures(
    textures: &mut HashMap<egui::TextureId, Texture>,
    delta: &mut egui::TexturesDelta,
) {
    for (id, deltas) in &delta.set {
        for delta in deltas {
            let egui::ImageData::Color(image) = &delta.image;
            if let Some([left, top]) = delta.pos {
                let texture = textures
                    .get_mut(id)
                    .expect("partial update of a known texture");
                for row in 0..image.size[1] {
                    let target = (top + row) * texture.size[0] + left;
                    let source = row * image.size[0];
                    texture.pixels[target..target + image.size[0]]
                        .copy_from_slice(&image.pixels[source..source + image.size[0]]);
                }
            } else {
                textures.insert(
                    *id,
                    Texture {
                        size: image.size,
                        pixels: image.pixels.clone(),
                    },
                );
            }
        }
    }
    delta.clear();
}

fn edge(a: egui::Pos2, b: egui::Pos2, p: egui::Pos2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

/// Premultiplied source-over, in gamma space like the live renderer.
fn blend(pixmap: &mut tiny_skia::Pixmap, x: u32, y: u32, source: [f32; 4]) {
    let index = ((y * pixmap.width() + x) * 4) as usize;
    let data = &mut pixmap.data_mut()[index..index + 4];
    let keep = 1.0 - source[3] / 255.0;
    for (channel, value) in data.iter_mut().zip(source) {
        *channel = (value + f32::from(*channel) * keep).round().min(255.0) as u8;
    }
}

fn paint_triangle(
    pixmap: &mut tiny_skia::Pixmap,
    texture: &Texture,
    clip: egui::Rect,
    corners: [egui::epaint::Vertex; 3],
) {
    let [a, b, c] = corners.map(|vertex| egui::pos2(vertex.pos.x * SCALE, vertex.pos.y * SCALE));
    let area = edge(a, b, c);
    if area.abs() < f32::EPSILON {
        return;
    }
    let bounds = egui::Rect::from_points(&[a, b, c]).intersect(clip);
    if !bounds.is_positive() {
        return;
    }
    let width = pixmap.width();
    let height = pixmap.height();
    for y in bounds.top().floor().max(0.0) as u32..(bounds.bottom().ceil() as u32).min(height) {
        for x in bounds.left().floor().max(0.0) as u32..(bounds.right().ceil() as u32).min(width) {
            let point = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
            let w0 = edge(b, c, point) / area;
            let w1 = edge(c, a, point) / area;
            let w2 = edge(a, b, point) / area;
            // A shared edge belongs to both triangles; the epsilon avoids seams.
            if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                continue;
            }
            let uv = egui::pos2(
                corners[0].uv.x * w0 + corners[1].uv.x * w1 + corners[2].uv.x * w2,
                corners[0].uv.y * w0 + corners[1].uv.y * w1 + corners[2].uv.y * w2,
            );
            let texel = texture.sample(uv);
            let colors = corners.map(|vertex| vertex.color.to_array().map(f32::from));
            let source = std::array::from_fn(|i| {
                (colors[0][i] * w0 + colors[1][i] * w1 + colors[2][i] * w2) * texel[i] / 255.0
            });
            blend(pixmap, x, y, source);
        }
    }
}

/// Lay out `draw` until it settles, then paint it on a viewport-gray backdrop.
pub(crate) fn render(
    name: &str,
    size: egui::Vec2,
    theme: crate::settings::ThemePreference,
    mut draw: impl FnMut(&egui::Context),
) -> PathBuf {
    let ctx = egui::Context::default();
    ctx.set_visuals(crate::ui::theme::viewer_visuals(theme));
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    ctx.set_pixels_per_point(SCALE);
    crate::i18n::install_font_fallbacks(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut textures = HashMap::new();
    let mut shapes = Vec::new();
    // Window position and measured size resolve over the first passes.
    for pass in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(pass)),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| draw(ui.ctx()));
        apply_textures(&mut textures, &mut output.textures_delta);
        shapes = output.shapes;
    }
    let primitives = ctx.tessellate(shapes, SCALE);

    let mut pixmap = tiny_skia::Pixmap::new((size.x * SCALE) as u32, (size.y * SCALE) as u32)
        .expect("frame pixmap");
    pixmap.fill(if theme == crate::settings::ThemePreference::Dark {
        tiny_skia::Color::from_rgba8(38, 42, 50, 255)
    } else {
        tiny_skia::Color::from_rgba8(227, 230, 234, 255)
    });
    for primitive in primitives {
        let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
            continue;
        };
        let texture = textures.get(&mesh.texture_id).expect("uploaded texture");
        let clip = egui::Rect::from_min_max(
            (primitive.clip_rect.min.to_vec2() * SCALE).to_pos2(),
            (primitive.clip_rect.max.to_vec2() * SCALE).to_pos2(),
        );
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let corners = [0, 1, 2].map(|i| mesh.vertices[triangle[i] as usize]);
            paint_triangle(&mut pixmap, texture, clip, corners);
        }
    }

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/panel-frames");
    std::fs::create_dir_all(&dir).expect("frames dir");
    let path = dir.join(format!("{name}.png"));
    pixmap.save_png(&path).expect("save frame");
    path
}
