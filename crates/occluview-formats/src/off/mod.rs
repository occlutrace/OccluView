//! OFF reader: ASCII OFF and `OFF BINARY`.
//!
//! Both readers fan-triangulate polygons with more than three corners, skip faces
//! with fewer than three, and reject bytes after the declared elements.

// Counts and coordinates are bounded by the admitted input before casting.
#![allow(clippy::cast_possible_truncation)]

mod ascii;
mod binary;

use std::mem::size_of;

use occluview_core::Mesh;

use self::ascii::read_ascii;
use self::binary::read_binary;
use crate::error::FormatError;

/// Cap a declared element count at what `available_bytes` can hold; bounds the reservation only.
fn bounded_capacity<T>(declared: usize, available_bytes: usize) -> usize {
    declared.min(available_bytes / size_of::<T>().max(1))
}

/// Read an OFF file from raw bytes.
///
/// # Errors
/// Returns [`FormatError`] on budget overflow, an unknown signature, or a parse failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(crate::memory::estimate_file_peak_bytes(
        crate::probe::FormatKind::Off,
        bytes,
        0,
    )?)?;
    read_admitted(bytes)
}

/// Read OFF bytes whose memory estimate has already been checked.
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
