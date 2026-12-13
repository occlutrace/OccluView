use super::super::{
    closest_feature_on_triangle, ClosestTriangleFeature, Soup, SurfaceHit, SurfaceIndex,
};
use glam::DVec3;

/// A flat `n` x `n` grid of quads on z = 0, spacing `step`, as a soup.
pub(super) fn plane(n: usize, step: f64) -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::with_capacity((n + 1) * (n + 1) * 3);
    for j in 0..=n {
        for i in 0..=n {
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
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

/// Deterministic xorshift source for reproducible scattered queries.
pub(super) struct Xorshift(u64);

impl Xorshift {
    pub(super) fn new() -> Self {
        Self(0x2545_F491_4F6C_DD1D)
    }

    /// The next value in `[0, 1)`.
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// The next point inside the given box.
    pub(super) fn point(&mut self, low: DVec3, high: DVec3) -> DVec3 {
        let unit = DVec3::new(self.unit(), self.unit(), self.unit());
        low + (high - low) * unit
    }
}

/// The answer a full scan over every triangle gives, with the query's own
/// tie-break. This is the definition the index must reproduce.
#[allow(clippy::float_cmp)]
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
    best.map(|(_, triangle, point, slot, feature)| index.surface_hit(slot, triangle, point, feature))
}

/// Compare the two answers on every field a caller can observe.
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

/// Even quads, a bumpy sheet with uneven triangle sizes, and two far slabs
/// with a wide empty gap.
pub(super) fn awkward_mesh() -> (Vec<f32>, Vec<u32>) {
    let (mut positions, mut indices) = plane(11, 0.9);

    let mut scatter = Xorshift::new();
    let base = u32::try_from(positions.len() / 3).unwrap();
    let side = 9u32;
    for j in 0..=side {
        for i in 0..=side {
            let step = 0.3 + f64::from(i) * 0.25;
            #[allow(clippy::cast_possible_truncation)]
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

    // Two isolated slabs, far enough out that most of the grid between them is
    // empty: the case where a query has to prove a large volume holds nothing.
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

/// A 3-4-5 tiled sheet at height `z`. Every longest edge is 5 mm, so the grid
/// cell is exactly 10 mm and boundaries land on round coordinates.
pub(super) fn sheet_3_4_5(z: f32, positions: &mut Vec<f32>, indices: &mut Vec<u32>) {
    let base = u32::try_from(positions.len() / 3).unwrap();
    let (columns, rows) = (4u32, 3u32);
    for row in 0..=rows {
        for column in 0..=columns {
            #[allow(clippy::cast_precision_loss)]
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
