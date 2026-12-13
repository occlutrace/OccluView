//! OFF reader (Object File Format): binary and ASCII Princeton OFF, with
//! n-gon faces fan-triangulated. Non-standard binary variants are unsupported.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap
)]

mod ascii;
mod binary;

use self::ascii::read_ascii;
use self::binary::read_binary;

use crate::error::FormatError;
use occluview_core::Mesh;
use std::mem::size_of;

/// Cap a file-declared element count at what the remaining bytes can hold.
/// Reserving a corrupt count would commit gigabytes and abort the process.
fn bounded_capacity<T>(declared: usize, remaining_bytes: usize) -> usize {
    declared.min(remaining_bytes / size_of::<T>().max(1))
}

/// Read an OFF file from raw bytes.
///
/// # Errors
/// Signature, truncation, malformed data, import budget, or index/build failure.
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
        // Also accepts "OFF\n", "OFF\r\n", and "OFF ST" (with normals).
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
