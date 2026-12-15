//! STL reader: binary and ASCII layout detection.

use occluview_core::Mesh;

use crate::error::FormatError;

const ESTIMATED_BYTES_PER_TRIANGLE: u64 = 240;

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

/// Reads an STL, detecting binary or ASCII layout.
/// # Errors
/// [`FormatError`] when no layout matches, the estimate is over budget, or the mesh build fails.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Reads an STL with the requested normal handling.
/// # Errors
/// [`FormatError`] when no layout matches, the estimate is over budget, or the mesh build fails.
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(estimate_peak_bytes(bytes)?)?;
    read_admitted(bytes, shading)
}

pub(crate) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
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

#[cfg(test)]
mod tests {
    #[test]
    fn binary_layout_matches_size_formula() {
        let mut bytes = occluview_core::test_support::binary_stl(&[[0.0; 12]; 3]);
        assert!(crate::stl::binary_layout_matches(&bytes));

        bytes.pop();
        assert!(!crate::stl::binary_layout_matches(&bytes));

        assert!(!crate::stl::binary_layout_matches(&[0u8; 10]));

        let mut bad = vec![0u8; 84];
        bad[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!crate::stl::binary_layout_matches(&bad));
    }
}
