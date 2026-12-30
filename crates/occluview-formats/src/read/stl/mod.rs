//! STL binary and ASCII layout detection.

use occluview_core::Mesh;

use crate::error::FormatError;

const ESTIMATED_BYTES_PER_TRIANGLE: u64 = 240;

pub mod ascii;
pub mod binary;
pub(crate) mod welded;

pub(crate) fn estimate_peak_bytes(bytes: &[u8]) -> Result<u64, FormatError> {
    let stripped = crate::strip_utf8_bom(bytes);
    if binary_layout_matches(bytes) {
        return Ok(binary::estimate_peak_bytes(bytes));
    }
    let omitted_bom_bytes =
        u64::try_from(bytes.len().saturating_sub(stripped.len())).unwrap_or(u64::MAX);
    if stripped.len() != bytes.len() && binary_layout_matches(stripped) {
        return Ok(binary::estimate_peak_bytes(stripped).saturating_add(omitted_bom_bytes));
    }
    if ascii::looks_like_ascii(stripped) {
        return ascii::estimate_peak_bytes(stripped)
            .map(|estimate| estimate.saturating_add(omitted_bom_bytes));
    }
    Ok(binary::estimate_peak_bytes(stripped).saturating_add(omitted_bom_bytes))
}

/// Reads an STL, detecting binary or ASCII layout.
///
/// # Errors
/// [`FormatError`] on unknown layout, over-budget estimate, or mesh build failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Reads an STL with the requested normal handling.
///
/// # Errors
/// [`FormatError`] on unknown layout, over-budget estimate, or mesh build failure.
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::support::memory::check_estimate(estimate_peak_bytes(bytes)?)?;
    read_admitted(bytes, shading)
}

pub(crate) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    if binary_layout_matches(bytes) {
        return binary::read_admitted(bytes, shading);
    }
    let stripped = crate::strip_utf8_bom(bytes);
    if stripped.len() != bytes.len() && binary_layout_matches(stripped) {
        return binary::read_admitted(stripped, shading);
    }
    if ascii::looks_like_ascii(stripped) {
        ascii::read_admitted(stripped, shading)
    } else {
        binary::read_admitted(stripped, shading)
    }
}

/// Whether `bytes` are exactly an 80-byte header, a little-endian triangle count and that many
/// 50-byte records.
#[must_use]
pub fn binary_layout_matches(bytes: &[u8]) -> bool {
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

#[cfg(test)]
mod tests;
