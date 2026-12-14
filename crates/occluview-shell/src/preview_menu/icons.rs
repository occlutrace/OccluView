//! CPU rasterizer for the Explorer preview context-menu icons. Each glyph becomes
//! a white straight-alpha mask that the Windows layer tints with the menu-text color.

// Cast-heavy rasterizer with short math names: the casts and the six-argument distance call are intentional.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_arguments
)]

use glam::Vec2;

/// One preview-menu glyph, one per actionable menu command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviewMenuIcon {
    /// Open externally: a tray/box with an arrow leaving it.
    Open,
    /// Four inward corner brackets: fit to frame.
    FitFrame,
    /// A subdivided triangle: wireframe mesh.
    Wireframe,
}

impl PreviewMenuIcon {
    /// Rasterize this glyph to a top-down straight-RGBA buffer of `size_px * size_px * 4` bytes; `size_px` is clamped to at least 1.
    pub(crate) fn rasterize(self, size_px: u32) -> Vec<u8> {
        let mut raster = Raster::new(size_px.max(1) as usize);
        self.paint(&mut raster);
        raster.into_rgba()
    }

    fn paint(self, r: &mut Raster) {
        let hw = 0.045;
        match self {
            Self::Open => paint_open(r, hw),
            Self::FitFrame => paint_fit(r, hw),
            Self::Wireframe => paint_wireframe(r, hw),
        }
    }
}

type Point = (f32, f32);

fn paint_open(r: &mut Raster, hw: f32) {
    r.polyline(
        &[(0.12, 0.44), (0.12, 0.86), (0.72, 0.86), (0.72, 0.52)],
        hw,
    );
    r.stroke((0.40, 0.58), (0.86, 0.16), hw);
    r.stroke((0.86, 0.16), (0.62, 0.18), hw);
    r.stroke((0.86, 0.16), (0.84, 0.42), hw);
}

fn paint_fit(r: &mut Raster, hw: f32) {
    let arm = 0.22;
    let (lo, hi) = (0.14, 0.86);
    r.stroke((lo, lo), (lo + arm, lo), hw);
    r.stroke((lo, lo), (lo, lo + arm), hw);
    r.stroke((hi, lo), (hi - arm, lo), hw);
    r.stroke((hi, lo), (hi, lo + arm), hw);
    r.stroke((lo, hi), (lo + arm, hi), hw);
    r.stroke((lo, hi), (lo, hi - arm), hw);
    r.stroke((hi, hi), (hi - arm, hi), hw);
    r.stroke((hi, hi), (hi, hi - arm), hw);
}

fn paint_wireframe(r: &mut Raster, hw: f32) {
    let a: Point = (0.50, 0.12);
    let b: Point = (0.12, 0.84);
    let c: Point = (0.88, 0.84);
    let ab: Point = midpoint(a, b);
    let bc: Point = midpoint(b, c);
    let ca: Point = midpoint(c, a);
    r.polyline(&[a, b, c, a], hw);
    r.polyline(&[ab, bc, ca, ab], hw);
}

#[expect(
    clippy::manual_midpoint,
    reason = "preserve established icon-pixel output"
)]
fn midpoint(a: Point, b: Point) -> Point {
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

/// A single-channel anti-aliased coverage buffer in `[0, 1]`, max-blended so overlaps do not darken.
struct Raster {
    size: usize,
    cov: Vec<f32>,
}

impl Raster {
    fn new(size: usize) -> Self {
        Self {
            size,
            cov: vec![0.0; size * size],
        }
    }

    fn blend(&mut self, x: usize, y: usize, c: f32) {
        if x < self.size && y < self.size && c > 0.0 {
            let i = y * self.size + x;
            if c > self.cov[i] {
                self.cov[i] = c;
            }
        }
    }

    /// A thick, round-capped segment between two normalized points; `hw_norm` is the
    /// half-width in normalized canvas units, where one unit spans the full edge.
    fn stroke(&mut self, a: Point, b: Point, hw_norm: f32) {
        let s = self.size as f32;
        let (ax, ay) = (a.0 * s, a.1 * s);
        let (bx, by) = (b.0 * s, b.1 * s);
        let hw = hw_norm * s;
        let (min_x, min_y, max_x, max_y) = self.bounds(
            ax.min(bx) - hw,
            ay.min(by) - hw,
            ax.max(bx) + hw,
            ay.max(by) + hw,
        );
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = dist_point_segment(px, py, ax, ay, bx, by);
                let c = (hw + 0.5 - d).clamp(0.0, 1.0);
                self.blend(x, y, c);
            }
        }
    }

    /// A connected polyline of normalized points. All segments use the same half-width.
    fn polyline(&mut self, pts: &[Point], hw_norm: f32) {
        for window in pts.windows(2) {
            self.stroke(window[0], window[1], hw_norm);
        }
    }

    fn bounds(
        &self,
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
    ) -> (usize, usize, usize, usize) {
        let last = self.size.saturating_sub(1);
        let clamp = |v: f32| (v.floor().max(0.0) as usize).min(last);
        (clamp(min_x), clamp(min_y), clamp(max_x), clamp(max_y))
    }

    fn into_rgba(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.size * self.size * 4);
        for c in self.cov {
            let a = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
            out.extend_from_slice(&[255, 255, 255, a]);
        }
        out
    }
}

fn dist_point_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let point = Vec2::new(px, py);
    let a = Vec2::new(ax, ay);
    let b = Vec2::new(bx, by);
    let (_, dist_sq) = occluview_geometry::closest_param_on_segment_2d(point, a, b);
    dist_sq.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_ICONS: [PreviewMenuIcon; 3] = [
        PreviewMenuIcon::Open,
        PreviewMenuIcon::FitFrame,
        PreviewMenuIcon::Wireframe,
    ];

    fn alpha_at(pixels: &[u8], size: usize, x: usize, y: usize) -> u8 {
        pixels[(y * size + x) * 4 + 3]
    }

    #[test]
    fn every_icon_rasterizes_to_the_requested_size() {
        for size in [16u32, 20, 32] {
            for icon in ALL_ICONS {
                let pixels = icon.rasterize(size);
                assert_eq!(
                    pixels.len(),
                    (size * size * 4) as usize,
                    "icon {icon:?} at {size}px should fill the buffer"
                );
            }
        }
    }

    #[test]
    fn icons_draw_something_but_leave_transparent_padding() {
        let size = 16usize;
        for icon in ALL_ICONS {
            let pixels = icon.rasterize(size as u32);
            let total_alpha: u32 = pixels
                .iter()
                .skip(3)
                .step_by(4)
                .map(|&a| u32::from(a))
                .sum();
            assert!(
                total_alpha > 0,
                "icon {icon:?} should draw at least one pixel"
            );
            for (x, y) in [(0, 0), (size - 1, 0), (0, size - 1), (size - 1, size - 1)] {
                assert_eq!(
                    alpha_at(&pixels, size, x, y),
                    0,
                    "icon {icon:?} should keep corner ({x},{y}) transparent"
                );
            }
        }
    }

    #[test]
    fn drawn_pixels_are_white_with_coverage_in_alpha() {
        for icon in ALL_ICONS {
            let pixels = icon.rasterize(16);
            for chunk in pixels.as_chunks::<4>().0 {
                if chunk[3] > 0 {
                    assert_eq!(
                        [chunk[0], chunk[1], chunk[2]],
                        [255, 255, 255],
                        "icon {icon:?} must emit a white straight-alpha mask"
                    );
                }
            }
        }
    }
}
