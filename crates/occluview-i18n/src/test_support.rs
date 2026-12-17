//! Test-only catalog build counter.

use std::cell::Cell;

thread_local! {
    static CATALOG_BUILDS: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn reset_catalog_builds() {
    CATALOG_BUILDS.with(|count| count.set(0));
}

pub(super) fn record_catalog_build() {
    CATALOG_BUILDS.with(|count| count.set(count.get() + 1));
}

pub(super) fn catalog_builds() -> usize {
    CATALOG_BUILDS.with(Cell::get)
}
