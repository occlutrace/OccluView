//! OFF reader for ASCII OFF and big-endian `OFF BINARY`.

#![expect(
    clippy::cast_possible_truncation,
    reason = "the import budget bounds vertex counts below u32::MAX"
)]

mod ascii;
mod binary;

use std::mem::size_of;

use occluview_core::Mesh;

use self::ascii::read_ascii;
use self::binary::read_binary;
use crate::error::FormatError;

fn bounded_capacity<T>(declared: usize, available_bytes: usize) -> usize {
    declared.min(available_bytes / size_of::<T>().max(1))
}

fn validate_face_index(idx: u32, at_index: usize, v_count: usize) -> Result<(), FormatError> {
    if idx as usize >= v_count {
        return Err(FormatError::Core(
            occluview_core::CoreError::IndexOutOfRange {
                at_index,
                value: idx,
                vertex_count: v_count as u32,
            },
        ));
    }
    Ok(())
}

/// Read an OFF file from raw bytes.
///
/// # Errors
/// [`FormatError`] on budget overflow, an unknown signature, or a parse failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    crate::support::memory::check_estimate(crate::support::memory::estimate_file_peak_bytes(
        crate::probe::FormatKind::Off,
        bytes,
        0,
    )?)?;
    read_admitted(bytes)
}

pub(crate) fn read_admitted(bytes: &[u8]) -> Result<Mesh, FormatError> {
    let bytes = crate::strip_utf8_bom(bytes);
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
