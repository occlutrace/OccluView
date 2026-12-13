//! Shared fixtures for the [`crate::deviation`] tests.
#![allow(clippy::expect_used)]

use super::{deviation, DeviationMap, DeviationSettings, Validity};
use crate::{CancelFlag, Orientation, Rigid, Soup, SurfaceIndex};

/// The magnitude ramp's zero colour, written out rather than read from the
/// table.
pub(super) const ZERO_RGBA: [u8; 4] = [49, 111, 216, 255];
/// At or beyond the display scale.
pub(super) const HOT_RGBA: [u8; 4] = [222, 77, 57, 255];

/// Two triangles forming a 10 x 10 sheet on z = 0, outward normal +Z.
pub(super) fn sheet() -> (Vec<f32>, Vec<u32>) {
    (
        vec![
            0.0, 0.0, 0.0, //
            10.0, 0.0, 0.0, //
            10.0, 10.0, 0.0, //
            0.0, 10.0, 0.0,
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
}

/// The same piecewise-planar offset field on x = 0..10 and y = 0..10.
/// The offset rises linearly from 0 to 0.2 mm by x = 5, then stays flat;
/// adding x samples in the flat half changes sampling density, not geometry.
pub(super) fn offset_profile_grid(x_coordinates: &[f32]) -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::new();
    for y in 0_u16..=10 {
        for &x in x_coordinates {
            let z = if x < 5.0 { x * 0.04 } else { 0.2 };
            positions.extend_from_slice(&[x, f32::from(y), z]);
        }
    }

    let stride = u32::try_from(x_coordinates.len()).expect("small test grid");
    let mut indices = Vec::new();
    for row in 0_u32..10 {
        for column in 0..(stride - 1) {
            let a = row * stride + column;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    (positions, indices)
}

pub(super) fn settings() -> DeviationSettings {
    DeviationSettings {
        influence_radius_mm: 3.0,
        orientation: Orientation::Match,
    }
}

pub(super) fn lifted(positions: &[f32], by: f32) -> Vec<f32> {
    positions
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|point| [point[0], point[1], point[2] + by])
        .collect()
}

/// `count` vertices strung along a diagonal inside the fixed `sheet()`, well
/// clear of its 10 x 10 bounds. Used wherever a test needs enough measured
/// vertices to clear `MIN_MEASURED` rather than tripping the floor by
/// accident.
pub(super) fn many_positions(count: usize) -> Vec<f32> {
    (0..count)
        .flat_map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let along = index as f32 / count as f32 * 9.0;
            [along, along, 0.0]
        })
        .collect()
}

pub(super) fn map_of(
    moving: &[f32],
    indices: &[u32],
    settings: &DeviationSettings,
) -> DeviationMap {
    let (fixed_positions, fixed_indices) = sheet();
    let index = SurfaceIndex::build(Soup {
        positions: &fixed_positions,
        indices: &fixed_indices,
        mask: None,
    })
    .unwrap();
    deviation(
        Soup {
            positions: moving,
            indices,
            mask: None,
        },
        &index,
        Rigid::IDENTITY,
        settings,
        &CancelFlag::new(),
    )
}

/// `count` measured vertices, each with a fixed small deviation. Both halves
/// of the floor test below use this shape, so the count is the only thing
/// that differs between them.
pub(super) fn all_measured(count: u32) -> DeviationMap {
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    DeviationMap {
        signed_mm: vec![0.05; count],
        validity: vec![Validity::Measured; count],
    }
}

/// A `nx` x `ny` grid on z = 0 from (`x0`, `y0`), spacing `step`.
pub(super) fn grid(x0: f32, y0: f32, nx: u32, ny: u32, step: f32) -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            #[allow(clippy::cast_precision_loss)]
            positions.extend_from_slice(&[x0 + i as f32 * step, y0 + j as f32 * step, 0.0]);
        }
    }
    let mut indices = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let a = j * (nx + 1) + i;
            let (b, c, d) = (a + 1, a + nx + 1, a + nx + 2);
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    (positions, indices)
}

pub(super) fn map_against(
    fixed: (&[f32], &[u32], Option<&[u8]>),
    moving: (&[f32], &[u32]),
) -> DeviationMap {
    let index = SurfaceIndex::build(Soup {
        positions: fixed.0,
        indices: fixed.1,
        mask: fixed.2,
    })
    .expect("fixed index");
    deviation(
        Soup {
            positions: moving.0,
            indices: moving.1,
            mask: None,
        },
        &index,
        Rigid::IDENTITY,
        &DeviationSettings {
            influence_radius_mm: 2.0,
            orientation: Orientation::Match,
        },
        &CancelFlag::new(),
    )
}
