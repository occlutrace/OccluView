//! STL reading. Binary is chosen when the bytes match the exact size formula;
//! otherwise ASCII when the text begins with `solid`; otherwise the binary
//! reader reports the truncation.
//!
//! Tolerance rules live in the [`ascii`] and [`binary`] module docs.

pub mod ascii;
pub mod binary;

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

use crate::error::FormatError;
use occluview_core::Mesh;

/// Read an STL from raw bytes, choosing the parser by content: binary when the
/// size formula matches, otherwise ASCII when the text begins with `solid`.
///
/// # Errors
/// See [`FormatError`]. Parsers never panic.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// As [`read`], choosing how vertex normals are produced.
///
/// # Errors
/// See [`read`].
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(estimate_peak_bytes(bytes)?)?;
    read_admitted(bytes, shading)
}

pub(crate) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    // Binary is judged on the raw bytes first: its 80-byte header may itself
    // start with a BOM, so stripping before the size check would shift the
    // count from offset 80 to 83. The stripped check covers a real BOM in
    // front of a binary file or an ASCII file.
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

/// True when `bytes` has exactly the size implied by its declared count
/// (`84 + 50 * count`).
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
