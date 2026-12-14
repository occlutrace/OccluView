//! OFF reader: ASCII OFF and Geomview binary OFF, n-gons fan-triangulated.

// Counts are nonnegative integers bounded by the admitted input; coordinates
// are checked in the f32 range before narrowing.
#![allow(clippy::cast_possible_truncation)]

mod ascii;
mod binary;

use std::mem::size_of;

use occluview_core::Mesh;

use self::ascii::read_ascii;
use self::binary::read_binary;
use crate::error::FormatError;

/// Cap a file-declared element count at what the remaining bytes can hold.
fn bounded_capacity<T>(declared: usize, remaining_bytes: usize) -> usize {
    declared.min(remaining_bytes / size_of::<T>().max(1))
}

/// Read an OFF file from raw bytes.
///
/// # Errors
/// Returns [`FormatError`] when the memory estimate exceeds the import budget, the signature is neither ASCII nor binary OFF, or the body cannot be parsed.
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
