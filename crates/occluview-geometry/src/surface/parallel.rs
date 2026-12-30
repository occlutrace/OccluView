//! Large arrays filled on every core, with a refused allocation reported instead of an abort.

use std::sync::atomic::AtomicU32;

use rayon::prelude::*;

use super::{GeometryControl, GeometryStop};

/// Collect `items` in order.
fn gathered<T: Send>(
    items: impl IndexedParallelIterator<Item = T>,
) -> Result<Vec<T>, GeometryStop> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(items.len())
        .map_err(|_| GeometryStop::ResourceLimit)?;
    values.par_extend(items);
    Ok(values)
}

/// [`gathered`], with a refusal recorded on `control`.
pub(super) fn collected<T: Send>(
    items: impl IndexedParallelIterator<Item = T>,
    control: &GeometryControl,
) -> Result<Vec<T>, GeometryStop> {
    gathered(items).map_err(|stop| control.stop(stop))
}

pub(super) fn filled<T: Copy + Send + Sync>(
    count: usize,
    value: T,
) -> Result<Vec<T>, GeometryStop> {
    gathered((0..count).into_par_iter().map(|_| value))
}

/// Cells that tasks may write in any order; each task writes its own.
pub(super) fn atomics(count: usize, value: u32) -> Result<Vec<AtomicU32>, GeometryStop> {
    gathered((0..count).into_par_iter().map(|_| AtomicU32::new(value)))
}

/// The settled values, in the same allocation.
pub(super) fn plain(cells: Vec<AtomicU32>) -> Vec<u32> {
    cells.into_iter().map(AtomicU32::into_inner).collect()
}
