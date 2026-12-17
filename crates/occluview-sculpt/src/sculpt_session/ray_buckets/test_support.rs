//! Test-only counter for batched bucket compaction passes.

use std::cell::Cell;

thread_local! {
    static LAST_BATCH_CELL_PASSES: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn reset_batch_cell_passes() {
    LAST_BATCH_CELL_PASSES.with(|passes| passes.set(0));
}

pub(super) fn record_batch_cell_passes(passes: usize) {
    LAST_BATCH_CELL_PASSES.with(|slot| slot.set(passes));
}

pub(super) fn last_batch_cell_passes() -> usize {
    LAST_BATCH_CELL_PASSES.with(Cell::get)
}
