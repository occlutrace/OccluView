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

// Ordinary polygons stay inside the per-input allowance; large faces need their
// triangulation buffers charged explicitly.
const LARGE_FACE_CORNERS: usize = 64;

fn add_face_workspace(
    workspace: &mut u64,
    corners: usize,
    index_initial_capacity: usize,
    points_capacity: usize,
    triangles_capacity: usize,
) {
    if corners <= LARGE_FACE_CORNERS {
        return;
    }
    let index_capacity =
        crate::support::memory::vec_capacity_from::<u32>(index_initial_capacity, corners);
    let bytes = index_capacity
        .saturating_mul(size_of::<u32>())
        .saturating_add(points_capacity.saturating_mul(size_of::<glam::Vec3>()))
        .saturating_add(triangles_capacity.saturating_mul(size_of::<[usize; 3]>()));
    *workspace = workspace.saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
}

pub(crate) fn triangulation_workspace_bytes(bytes: &[u8]) -> u64 {
    let bytes = crate::strip_utf8_bom(bytes);
    if bytes.starts_with(b"OFF BINARY") {
        binary::triangulation_workspace_bytes(bytes)
    } else if bytes.starts_with(b"OFF") {
        ascii::triangulation_workspace_bytes(bytes)
    } else {
        0
    }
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
