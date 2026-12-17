//! Deterministic CPU-only fallback thumbnails: a neutral studio cube on a
//! transparent background; `Corrupt` adds a "!" badge. No GPU, filesystem,
//! fonts, or platform APIs.

#![allow(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    reason = "bounded pixel-math casts and conventional short coordinate names"
)]

use occluview_render::ThumbnailSpec;

/// Placeholder cube style selected by the thumbnail verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceholderKind {
    /// Neutral cube for inputs that were not rendered.
    Plain,
    /// Cube plus a "!" badge for a decode failure.
    Corrupt,
}

const FACE_TOP: [u8; 3] = [201, 206, 212];

const FACE_RIGHT: [u8; 3] = [170, 176, 183];

const FACE_LEFT: [u8; 3] = [140, 146, 153];

const BADGE_DISC: [u8; 3] = [84, 90, 99];

const BADGE_GLYPH: [u8; 3] = [228, 231, 235];

const SQRT3_OVER_2: f32 = 0.866_025_4;

const SUPERSAMPLE: usize = 3;

/// RGBA [`PlaceholderKind::Plain`] cube with an opaque body and transparent background.
#[must_use]
pub fn placeholder_thumbnail(spec: ThumbnailSpec) -> Vec<u8> {
    placeholder_thumbnail_kind(spec, PlaceholderKind::Plain)
}

/// RGBA placeholder of `kind`, rows top-to-bottom, `side * side * 4` long with
/// `side = max(spec.size_px, 1)`; pure and deterministic.
#[must_use]
pub fn placeholder_thumbnail_kind(spec: ThumbnailSpec, kind: PlaceholderKind) -> Vec<u8> {
    let size = usize::from(spec.size_px.max(1));
    let mut pixels = vec![0u8; size * size * 4];
    draw_studio_cube(&mut pixels, size);
    if kind == PlaceholderKind::Corrupt {
        draw_corrupt_badge(&mut pixels, size);
    }
    pixels
}

struct CubeFace {
    quad: [[f32; 2]; 4],
    color: [u8; 3],
}

fn cube_faces(size: usize) -> [CubeFace; 3] {
    let s = size as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;
    let r = s * 0.34;
    let hx = SQRT3_OVER_2 * r;

    let top = [cx, cy - r];
    let upper_right = [cx + hx, cy - r * 0.5];
    let lower_right = [cx + hx, cy + r * 0.5];
    let bottom = [cx, cy + r];
    let lower_left = [cx - hx, cy + r * 0.5];
    let upper_left = [cx - hx, cy - r * 0.5];
    let mid = [cx, cy];

    [
        CubeFace {
            quad: [top, upper_right, mid, upper_left],
            color: FACE_TOP,
        },
        CubeFace {
            quad: [upper_right, lower_right, bottom, mid],
            color: FACE_RIGHT,
        },
        CubeFace {
            quad: [upper_left, mid, bottom, lower_left],
            color: FACE_LEFT,
        },
    ]
}

fn draw_studio_cube(pixels: &mut [u8], size: usize) {
    let faces = cube_faces(size);
    let ss = SUPERSAMPLE;
    let sub_total = (ss * ss) as u32;
    let inv = 1.0 / ss as f32;

    for y in 0..size {
        for x in 0..size {
            let mut covered = 0u32;
            let mut sum = [0u32; 3];
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = x as f32 + (sx as f32 + 0.5) * inv;
                    let py = y as f32 + (sy as f32 + 0.5) * inv;
                    if let Some(color) = face_color_at(&faces, px, py) {
                        sum[0] += u32::from(color[0]);
                        sum[1] += u32::from(color[1]);
                        sum[2] += u32::from(color[2]);
                        covered += 1;
                    }
                }
            }
            if covered == 0 {
                continue;
            }
            let idx = (y * size + x) * 4;
            pixels[idx] = (sum[0] / covered) as u8;
            pixels[idx + 1] = (sum[1] / covered) as u8;
            pixels[idx + 2] = (sum[2] / covered) as u8;
            pixels[idx + 3] = ((covered * 255) / sub_total) as u8;
        }
    }
}

fn face_color_at(faces: &[CubeFace; 3], px: f32, py: f32) -> Option<[u8; 3]> {
    faces
        .iter()
        .find(|face| point_in_quad(&face.quad, px, py))
        .map(|face| face.color)
}

fn point_in_quad(quad: &[[f32; 2]; 4], px: f32, py: f32) -> bool {
    let mut positive = false;
    let mut negative = false;
    for i in 0..4 {
        let a = quad[i];
        let b = quad[(i + 1) % 4];
        let cross = (b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0]);
        if cross > 0.0 {
            positive = true;
        } else if cross < 0.0 {
            negative = true;
        }
        if positive && negative {
            return false;
        }
    }
    true
}

fn draw_corrupt_badge(pixels: &mut [u8], size: usize) {
    let s = size as f32;
    let bcx = s * 0.73;
    let bcy = s * 0.73;
    let br = (s * 0.13).max(3.0);
    let ss = SUPERSAMPLE;
    let sub_total = (ss * ss) as f32;
    let inv = 1.0 / ss as f32;

    let lo_x = ((bcx - br - 1.0).floor().max(0.0)) as usize;
    let lo_y = ((bcy - br - 1.0).floor().max(0.0)) as usize;
    let hi_x = ((bcx + br + 1.0).ceil() as usize).min(size);
    let hi_y = ((bcy + br + 1.0).ceil() as usize).min(size);

    for y in lo_y..hi_y {
        for x in lo_x..hi_x {
            let mut disc_hits = 0.0_f32;
            let mut glyph_hits = 0.0_f32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = x as f32 + (sx as f32 + 0.5) * inv;
                    let py = y as f32 + (sy as f32 + 0.5) * inv;
                    let dx = px - bcx;
                    let dy = py - bcy;
                    if dx * dx + dy * dy > br * br {
                        continue;
                    }
                    disc_hits += 1.0;
                    if glyph_covers(dx, dy, br) {
                        glyph_hits += 1.0;
                    }
                }
            }
            if disc_hits == 0.0 {
                continue;
            }
            let glyph_fraction = glyph_hits / disc_hits;
            let color = [
                blend_channel(BADGE_DISC[0], BADGE_GLYPH[0], glyph_fraction),
                blend_channel(BADGE_DISC[1], BADGE_GLYPH[1], glyph_fraction),
                blend_channel(BADGE_DISC[2], BADGE_GLYPH[2], glyph_fraction),
            ];
            let alpha = disc_hits / sub_total;
            blend_over(pixels, (y * size + x) * 4, color, alpha);
        }
    }
}

fn glyph_covers(dx: f32, dy: f32, br: f32) -> bool {
    let stem = dx.abs() <= br * 0.15 && dy >= -br * 0.52 && dy <= br * 0.14;
    let dot_dy = dy - br * 0.40;
    let dot = dx * dx + dot_dy * dot_dy <= (br * 0.17) * (br * 0.17);
    stem || dot
}

fn blend_channel(from: u8, to: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (f32::from(from) * (1.0 - t) + f32::from(to) * t).round() as u8
}

fn blend_over(pixels: &mut [u8], idx: usize, src: [u8; 3], alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    let dst_a = f32::from(pixels[idx + 3]) / 255.0;
    let out_a = alpha + dst_a * (1.0 - alpha);
    if out_a <= f32::EPSILON {
        return;
    }
    for c in 0..3 {
        let src_c = f32::from(src[c]);
        let dst_c = f32::from(pixels[idx + c]);
        let value = (src_c * alpha + dst_c * dst_a * (1.0 - alpha)) / out_a;
        pixels[idx + c] = value.round().clamp(0.0, 255.0) as u8;
    }
    pixels[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests;
