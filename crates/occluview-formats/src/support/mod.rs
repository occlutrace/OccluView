//! Shared format helpers: companion files, texture decoding, memory estimates and load tests.

pub(crate) mod companions;
pub(crate) mod memory;
pub(crate) mod polygon;
pub(crate) mod texture_coordinates;
pub(crate) mod texture_decode;

#[cfg(test)]
#[path = "tests/load_perf.rs"]
mod load_perf;
