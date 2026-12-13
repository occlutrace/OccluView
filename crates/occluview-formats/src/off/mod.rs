//! OFF reader (Object File Format).
//!
//! Standard Princeton OFF: `OFF BINARY\n` header + 3x LE i32 counts + LE f64
//! positions + LE i32 face indices; ASCII variant also supported. N-gon faces
//! are fan-triangulated. Some dental CAD software emits a non-standard binary
//! OFF variant (BE floats, compressed) that is not supported here.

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
///
/// A corrupt header can claim billions of elements; reserving for it would
/// commit gigabytes and abort the process on Windows. The divisor is the
/// element size, so a truthful header still gets its exact count; capping at
/// the byte count instead would reserve 12x the file for a `Vec3`.
fn bounded_capacity<T>(declared: usize, remaining_bytes: usize) -> usize {
    declared.min(remaining_bytes / size_of::<T>().max(1))
}

/// Read an OFF file from raw bytes.
///
/// # Errors
/// - [`FormatError::BadSignature`] if not an OFF file.
/// - [`FormatError::Truncated`] if the data ends mid-record.
/// - [`FormatError::Malformed`] for structurally invalid data.
/// - [`FormatError::MemoryBudgetExceeded`] if the file exceeds the import budget.
/// - [`FormatError::Core`] for index-out-of-range or a failed mesh build.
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
        // "OFF", "OFF\n", "OFF\r\n", or "OFF ST" (with normals): ASCII.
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
