//! STL reading. The binary reader is chosen when the file length equals the sum of
//! an 80-byte header, a 4-byte little-endian count, and that many 50-byte records;
//! otherwise the ASCII reader when the first 512 bytes contain no ASCII control
//! byte other than whitespace and start with `solid` followed by whitespace;
//! otherwise the binary reader, which accepts an overstated count while every
//! record is complete. The fallback layout checks run after a leading UTF-8 BOM.

use crate::error::FormatError;
use occluview_core::Mesh;

/// Estimated retained bytes per triangle used by the STL memory estimates.
const ESTIMATED_BYTES_PER_TRIANGLE: u64 = 240;

pub mod ascii;
pub mod binary;

/// Peak bytes for an STL import: source bytes plus the per-triangle estimate for
/// the chosen binary or ASCII layout.
pub(crate) fn estimate_peak_bytes(bytes: &[u8]) -> Result<u64, FormatError> {
    let stripped = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if binary_layout_matches(bytes) {
        return binary::estimate_peak_bytes(bytes);
    }
    if stripped.len() != bytes.len() && binary_layout_matches(stripped) {
        return binary::estimate_peak_bytes(stripped);
    }
    if ascii::looks_like_ascii(stripped) {
        return ascii::estimate_peak_bytes(stripped);
    }
    binary::estimate_peak_bytes(bytes)
}

/// Read an STL, detecting binary or ASCII layout from the bytes.
///
/// # Errors
/// [`FormatError::Truncated`] or [`FormatError::Malformed`] when the bytes match no
/// STL layout or break the chosen one, [`FormatError::MemoryBudgetExceeded`] for an
/// over-budget estimate, and [`FormatError::Core`] when the mesh build fails.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Read an STL with the requested normal handling.
///
/// # Errors
/// [`FormatError::Truncated`] or [`FormatError::Malformed`] when the bytes match no
/// STL layout or break the chosen one, [`FormatError::MemoryBudgetExceeded`] for an
/// over-budget estimate, and [`FormatError::Core`] when the mesh build fails.
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(estimate_peak_bytes(bytes)?)?;
    read_admitted(bytes, shading)
}

/// Route admitted STL bytes to the binary or ASCII reader with `shading`.
pub(crate) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    // Check raw bytes first: a binary header may itself start with a BOM.
    if binary_layout_matches(bytes) {
        return binary::read_admitted(bytes, shading);
    }
    let stripped = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if stripped.len() != bytes.len() && binary_layout_matches(stripped) {
        return binary::read_admitted(stripped, shading);
    }
    if ascii::looks_like_ascii(stripped) {
        ascii::read_admitted(stripped, shading)
    } else {
        binary::read_admitted(bytes, shading)
    }
}

/// Whether `bytes` is exactly an 80-byte header, a 4-byte little-endian count,
/// and that many 50-byte records.
pub(crate) fn binary_layout_matches(bytes: &[u8]) -> bool {
    const HEADER: usize = 80;
    const COUNT: usize = 4;
    const TRIANGLE: usize = 50;
    if bytes.len() < HEADER + COUNT {
        return false;
    }
    let Ok(raw) = bytes[HEADER..HEADER + COUNT].try_into() else {
        return false;
    };
    let count = u32::from_le_bytes(raw) as usize;
    count
        .checked_mul(TRIANGLE)
        .and_then(|payload| (HEADER + COUNT).checked_add(payload))
        == Some(bytes.len())
}
