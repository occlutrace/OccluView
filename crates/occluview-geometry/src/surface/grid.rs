use glam::DVec3;

use super::index::COARSE_BLOCK;
use super::{GeometryControl, GeometryStop};

/// Grid dimensions covering `extent` at `cell`, at least one cell per axis.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn grid_dims(extent: DVec3, cell: f64) -> [i64; 3] {
    let mut dims = [1i64; 3];
    for (dim, raw) in dims.iter_mut().zip(extent.to_array()) {
        let span = if raw.is_finite() { raw.max(0.0) } else { 0.0 };
        *dim = ((span / cell).floor() as i64).saturating_add(1).max(1);
    }
    dims
}

/// Total cell count, saturating instead of overflowing on absurd dimensions.
pub(super) fn cell_count(dims: [i64; 3]) -> usize {
    let product = dims[0]
        .saturating_mul(dims[1])
        .saturating_mul(dims[2])
        .max(1);
    usize::try_from(product).unwrap_or(usize::MAX)
}

/// The half of the 3x3x3 neighbourhood a forward raster sweep has already
/// visited, ending with the cell before this one on the same row.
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

/// Coarse blocks spanning `cells` fine cells, rounding up.
pub(super) fn block_count(cells: i64) -> i64 {
    (cells + COARSE_BLOCK - 1) / COARSE_BLOCK
}

/// Flat index of a coordinate in a grid of `dims`, or `None` when it falls
/// outside.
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

/// The coordinate a flat index stands for.
pub(super) fn coord_from_flat(dims: [i64; 3], flat: i64) -> [i64; 3] {
    let plane = dims[0] * dims[1];
    [flat % dims[0], (flat / dims[0]) % dims[1], flat / plane]
}

/// One raster sweep of the chessboard distance transform over `gaps`.
///
/// A chessboard distance is exactly the number of single steps through the
/// 3x3x3 neighbourhood, so a forward sweep against the already-visited half of
/// that neighbourhood and a backward sweep against the other half is exact.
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
