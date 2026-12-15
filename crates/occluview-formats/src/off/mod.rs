//! OFF reader for ASCII OFF and big-endian `OFF BINARY`, rejecting bytes after the declared
//! elements. Both readers fan-triangulate polygons and skip faces with fewer than three
//! corners; optional face colors are read only in `OFF BINARY`.

// Counts are checked i32 values; coordinates are rejected unless finite.
#![allow(clippy::cast_possible_truncation)]

mod ascii;
mod binary;

use std::mem::size_of;

use occluview_core::Mesh;

use self::ascii::read_ascii;
use self::binary::read_binary;
use crate::error::FormatError;

/// Capacity for `declared` elements of `T`, bounded by what `available_bytes` can hold.
fn bounded_capacity<T>(declared: usize, available_bytes: usize) -> usize {
    declared.min(available_bytes / size_of::<T>().max(1))
}

/// Read an OFF file from raw bytes.
/// # Errors
/// [`FormatError`] on budget overflow, an unknown signature, or a parse failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(crate::memory::estimate_file_peak_bytes(
        crate::probe::FormatKind::Off,
        bytes,
        0,
    )?)?;
    read_admitted(bytes)
}

pub(crate) fn read_admitted(bytes: &[u8]) -> Result<Mesh, FormatError> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes.starts_with(b"OFF BINARY") {
        read_binary(bytes)
    } else if bytes.starts_with(b"OFF") {
        read_ascii(bytes)
    } else {
        Err(FormatError::BadSignature {
            format: "OFF",
            offset: 0,
        })
    }
}

#[cfg(test)]
mod tests;
