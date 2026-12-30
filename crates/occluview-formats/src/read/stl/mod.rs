//! STL binary and ASCII layout detection.

use occluview_core::Mesh;

use crate::error::FormatError;

const ESTIMATED_BYTES_PER_TRIANGLE: u64 = 240;

pub mod ascii;
pub mod binary;
pub(crate) mod welded;

pub(crate) fn estimate_peak_bytes(bytes: &[u8]) -> Result<u64, FormatError> {
    let content = content(bytes);
    let omitted_bom_bytes =
        u64::try_from(bytes.len().saturating_sub(content.len())).unwrap_or(u64::MAX);
    let estimate = if is_ascii(content) {
        ascii::estimate_peak_bytes(content)?
    } else {
        binary::estimate_peak_bytes(content)
    };
    Ok(estimate.saturating_add(omitted_bom_bytes))
}

/// The bytes an STL reader starts from. A binary header is arbitrary and may itself begin with the
/// three bytes of a UTF-8 BOM, so they are dropped only for an exact binary layout behind them,
/// for ASCII, or when that leaves whole 50-byte records behind the header.
#[must_use]
pub fn content(bytes: &[u8]) -> &[u8] {
    if binary_layout_matches(bytes) {
        return bytes;
    }
    let stripped = crate::strip_utf8_bom(bytes);
    let whole_records = stripped
        .len()
        .checked_sub(binary::FIRST_TRIANGLE_OFFSET)
        .is_some_and(|payload| payload % binary::TRIANGLE_SIZE == 0);
    if binary_layout_matches(stripped) || ascii::looks_like_ascii(stripped) || whole_records {
        stripped
    } else {
        bytes
    }
}

/// Whether [`content`] is read as ASCII; an exact binary layout wins over a `solid` header.
fn is_ascii(content: &[u8]) -> bool {
    !binary_layout_matches(content) && ascii::looks_like_ascii(content)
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
    let content = content(bytes);
    if is_ascii(content) {
        ascii::read_admitted(content, shading)
    } else {
        binary::read_admitted(content, shading)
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
