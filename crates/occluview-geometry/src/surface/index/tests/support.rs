//! Shared fixtures and helpers for surface index tests.

use glam::DVec3;

use crate::surface::{Soup, SurfaceHit, SurfaceIndex};
use crate::{ClosestTriangleFeature, closest_feature_on_triangle};

/// A flat `n` x `n` grid of quads on z = 0, spacing `step`, as positions and indices.
pub(super) fn plane(n: usize, step: f64) -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::with_capacity((n + 1) * (n + 1) * 3);
    for j in 0..=n {
        for i in 0..=n {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_precision_loss,
                reason = "test grid indices and coordinates are small integers"
            )]
            {
                positions.push((i as f64 * step) as f32);
                positions.push((j as f64 * step) as f32);
                positions.push(0.0);
            }
        }
    }
    let mut indices = Vec::with_capacity(n * n * 6);
    let stride = u32::try_from(n + 1).unwrap();
    let span = u32::try_from(n).unwrap();
    for j in 0..span {
        for i in 0..span {
            let a = j * stride + i;
            indices.extend_from_slice(&[a, a + 1, a + stride]);
            indices.extend_from_slice(&[a + 1, a + stride + 1, a + stride]);
        }
    }
    (positions, indices)
}

pub(super) fn soup<'a>(positions: &'a [f32], indices: &'a [u32]) -> Soup<'a> {
    Soup {
        positions,
        indices,
        mask: None,
    }
}

pub(super) struct Xorshift(u64);

impl Xorshift {
    pub(super) fn new() -> Self {
        Self(0x2545_F491_4F6C_DD1D)
    }

    #[allow(
        clippy::cast_precision_loss,
        reason = "the test RNG mantissa narrows to f64 exactly"
    )]
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    pub(super) fn point(&mut self, low: DVec3, high: DVec3) -> DVec3 {
        let unit = DVec3::new(self.unit(), self.unit(), self.unit());
        low + (high - low) * unit
    }
}

/// Full scan of indexed facets for the closest hit; normals and border come from `surface_hit`.
#[allow(
    clippy::float_cmp,
    reason = "the brute-force oracle compares exact squared distances for ties"
)]
pub(super) fn brute_nearest(index: &SurfaceIndex, point: DVec3, radius: f64) -> Option<SurfaceHit> {
    if !point.is_finite() || !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let limit = radius * radius;
    let mut best: Option<(f64, u32, DVec3, usize, ClosestTriangleFeature)> = None;
    for (slot, corners) in index.corners.iter().enumerate() {
        let (candidate, feature) =
            closest_feature_on_triangle(point, corners[0], corners[1], corners[2]);
        let distance = (candidate - point).length_squared();
        if distance > limit {
            continue;
        }
        let source = index.sources[slot];
        let better = match best {
            None => true,
            Some((best_distance, best_source, _, _, _)) => {
                distance < best_distance || (distance == best_distance && source < best_source)
            }
        };
        if better {
            best = Some((distance, source, candidate, slot, feature));
        }
    }
    best.map(|(_, triangle, point, slot, feature)| {
        index.surface_hit(slot, triangle, point, feature)
    })
}

pub(super) fn assert_same(index: &SurfaceIndex, point: DVec3, radius: f64) {
    let shape = |hit: SurfaceHit| {
        (
            hit.triangle,
            hit.point.to_array(),
            hit.normal.to_array(),
            hit.pseudo_normal.to_array(),
            hit.on_border,
        )
    };
    assert_eq!(
        index.nearest(point, radius).map(shape),
        brute_nearest(index, point, radius).map(shape),
        "at {point:?} within {radius} mm"
    );
}

pub(super) fn awkward_mesh() -> (Vec<f32>, Vec<u32>) {
    let (mut positions, mut indices) = plane(11, 0.9);

    let mut scatter = Xorshift::new();
    let base = u32::try_from(positions.len() / 3).unwrap();
    let side = 9u32;
    for j in 0..=side {
        for i in 0..=side {
            let step = 0.3 + f64::from(i) * 0.25;
            #[allow(
                clippy::cast_possible_truncation,
                reason = "test coordinates narrow from f64 to f32"
            )]
            {
                positions.push((f64::from(i) * step) as f32);
                positions.push((f64::from(j) * 0.7) as f32);
                positions.push((2.5 + scatter.unit() * 1.5) as f32);
            }
        }
    }
    let stride = side + 1;
    for j in 0..side {
        for i in 0..side {
            let a = base + j * stride + i;
            indices.extend_from_slice(&[a, a + 1, a + stride]);
            indices.extend_from_slice(&[a + 1, a + stride + 1, a + stride]);
        }
    }

    for corner in [-14.0f32, 16.0] {
        let base = u32::try_from(positions.len() / 3).unwrap();
        positions.extend_from_slice(&[
            corner,
            corner,
            -6.0, //
            corner + 3.0,
            corner,
            -6.0, //
            corner + 3.0,
            corner + 3.0,
            -5.0, //
            corner,
            corner + 3.0,
            -5.0,
        ]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (positions, indices)
}

/// A 3-4-5 tiled sheet at height `z`; longest edges are 5 mm.
pub(super) fn sheet_3_4_5(z: f32, positions: &mut Vec<f32>, indices: &mut Vec<u32>) {
    let base = u32::try_from(positions.len() / 3).unwrap();
    let (columns, rows) = (4u32, 3u32);
    for row in 0..=rows {
        for column in 0..=columns {
            #[allow(
                clippy::cast_precision_loss,
                reason = "test grid indices are small integers"
            )]
            positions.extend_from_slice(&[(column * 3) as f32, (row * 4) as f32, z]);
        }
    }
    let stride = columns + 1;
    for row in 0..rows {
        for column in 0..columns {
            let corner = base + row * stride + column;
            indices.extend_from_slice(&[corner, corner + 1, corner + stride]);
            indices.extend_from_slice(&[corner + 1, corner + stride + 1, corner + stride]);
        }
    }
}
