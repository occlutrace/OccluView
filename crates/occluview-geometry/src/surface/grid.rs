//! Grid sizing, flat indexing and the chessboard distance transform for the
//! nearest-surface index; indices are `[x, y, z]` with x fastest.

use glam::DVec3;

use super::{GeometryControl, GeometryStop};

/// Grid dimensions at positive `cell`, one cell minimum; negative or non-finite extent lanes are 0.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn grid_dims(extent: DVec3, cell: f64) -> [i64; 3] {
    let mut dims = [1i64; 3];
    for (dim, raw) in dims.iter_mut().zip(extent.to_array()) {
        let span = if raw.is_finite() { raw.max(0.0) } else { 0.0 };
        *dim = ((span / cell).floor() as i64).saturating_add(1).max(1);
    }
    dims
}

pub(super) fn cell_count(dims: [i64; 3]) -> usize {
    let product = dims[0]
        .saturating_mul(dims[1])
        .saturating_mul(dims[2])
        .max(1);
    usize::try_from(product).unwrap_or(usize::MAX)
}

/// The 13 neighbours a forward sweep has already visited.
const EARLIER_OFFSETS: [[i64; 3]; 13] = [
    [-1, -1, -1],
    [0, -1, -1],
    [1, -1, -1],
    [-1, 0, -1],
    [0, 0, -1],
    [1, 0, -1],
    [-1, 1, -1],
    [0, 1, -1],
    [1, 1, -1],
    [-1, -1, 0],
    [0, -1, 0],
    [1, -1, 0],
    [-1, 0, 0],
];

pub(super) const COARSE_BLOCK: i64 = 4; // Cells per side of one coarse gap-map block.

pub(super) fn block_count(cells: i64) -> i64 {
    (cells + COARSE_BLOCK - 1) / COARSE_BLOCK
}

/// Flat index of a cell, or `None` when it falls outside `dims`.
pub(super) fn flat_index(dims: [i64; 3], cell: [i64; 3]) -> Option<usize> {
    if cell
        .iter()
        .zip(dims)
        .any(|(&value, dim)| value < 0 || value >= dim)
    {
        return None;
    }
    usize::try_from((cell[2] * dims[1] + cell[1]) * dims[0] + cell[0]).ok()
}

fn coord_from_flat(dims: [i64; 3], flat: i64) -> [i64; 3] {
    let plane = dims[0] * dims[1];
    [flat % dims[0], (flat / dims[0]) % dims[1], flat / plane]
}

/// One chessboard sweep over `gaps` (length `cell_count(dims)`, positive dims); saturates at 255.
pub(super) fn sweep(
    dims: [i64; 3],
    gaps: &mut [u8],
    forward: bool,
    control: &GeometryControl,
) -> Result<(), GeometryStop> {
    let total = i64::try_from(gaps.len()).unwrap_or(0);
    for step in 0..total {
        control.charge_operations(1)?;
        let flat = if forward { step } else { total - 1 - step };
        let Some(&current) = usize::try_from(flat).ok().and_then(|slot| gaps.get(slot)) else {
            continue;
        };
        if current == 0 {
            continue;
        }
        let cell = coord_from_flat(dims, flat);
        let sign = if forward { 1 } else { -1 };
        let mut best = current;
        for offset in EARLIER_OFFSETS {
            control.charge_operations(1)?;
            let neighbour = [
                cell[0] + sign * offset[0],
                cell[1] + sign * offset[1],
                cell[2] + sign * offset[2],
            ];
            if let Some(&found) = flat_index(dims, neighbour).and_then(|slot| gaps.get(slot)) {
                best = best.min(found.saturating_add(1));
            }
        }
        if let Some(entry) = usize::try_from(flat)
            .ok()
            .and_then(|slot| gaps.get_mut(slot))
        {
            *entry = best;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_dims_treats_negative_and_non_finite_extent_lanes_as_zero_span() {
        assert_eq!(grid_dims(DVec3::new(2.0, -3.0, f64::NAN), 1.0), [3, 1, 1]);
        assert_eq!(
            grid_dims(DVec3::new(f64::INFINITY, 0.0, 0.0), 1.0),
            [1, 1, 1]
        );
    }

    #[test]
    fn sweep_propagates_chessboard_distance_and_saturates_at_255() {
        let control = GeometryControl::unlimited();

        let mut line = [u8::MAX, 0, u8::MAX, u8::MAX, u8::MAX];
        sweep([5, 1, 1], &mut line, true, &control).unwrap();
        sweep([5, 1, 1], &mut line, false, &control).unwrap();
        assert_eq!(line, [1, 0, 1, 2, 3]);

        let mut long = [u8::MAX; 300];
        long[0] = 0;
        sweep([300, 1, 1], &mut long, true, &control).unwrap();
        assert_eq!(long[254], 254);
        assert_eq!(long[255], 255);
        assert_eq!(long[299], 255);
    }
}
