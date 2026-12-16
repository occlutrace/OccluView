//! STL binary and ASCII layout detection.

use occluview_core::Mesh;

use crate::error::FormatError;

const ESTIMATED_BYTES_PER_TRIANGLE: u64 = 240;

pub mod ascii;
pub mod binary;

pub(crate) fn estimate_peak_bytes(bytes: &[u8]) -> Result<u64, FormatError> {
    let stripped = crate::strip_utf8_bom(bytes);
    if binary_layout_matches(bytes) {
        return binary::estimate_peak_bytes(bytes);
    }
    let omitted_bom_bytes =
        u64::try_from(bytes.len().saturating_sub(stripped.len())).unwrap_or(u64::MAX);
    if stripped.len() != bytes.len() && binary_layout_matches(stripped) {
        return binary::estimate_peak_bytes(stripped)
            .map(|estimate| estimate.saturating_add(omitted_bom_bytes));
    }
    if ascii::looks_like_ascii(stripped) {
        return ascii::estimate_peak_bytes(stripped)
            .map(|estimate| estimate.saturating_add(omitted_bom_bytes));
    }
    binary::estimate_peak_bytes(bytes)
}

/// Reads an STL, detecting binary or ASCII layout.
/// # Errors
/// [`FormatError`] on unknown layout, over-budget estimate, or mesh build failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Reads an STL with the requested normal handling.
/// # Errors
/// [`FormatError`] on unknown layout, over-budget estimate, or mesh build failure.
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
    let stripped = crate::strip_utf8_bom(bytes);
    if stripped.len() != bytes.len() && binary_layout_matches(stripped) {
        return binary::read_admitted(stripped, shading);
    }
    if ascii::looks_like_ascii(stripped) {
        ascii::read_admitted(stripped, shading)
    } else {
        binary::read_admitted(bytes, shading)
    }
}

/// Whether `bytes` are exactly an 80-byte header, a little-endian triangle count and that many 50-byte records.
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

    #[test]
    fn bom_prefixed_stl_estimates_cover_the_whole_input() {
        let mut binary = vec![0xEF, 0xBB, 0xBF];
        binary.extend_from_slice(&occluview_core::test_support::binary_stl(&[]));
        let binary_estimate = super::estimate_peak_bytes(&binary).expect("binary estimate");
        assert!(
            binary_estimate >= binary.len() as u64,
            "binary estimate {binary_estimate} for {} bytes",
            binary.len()
        );

        let mut ascii = vec![0xEF, 0xBB, 0xBF];
        ascii.extend_from_slice(b"solid x\n");
        let ascii_estimate = super::estimate_peak_bytes(&ascii).expect("ASCII estimate");
        assert!(
            ascii_estimate >= ascii.len() as u64,
            "ASCII estimate {ascii_estimate} for {} bytes",
            ascii.len()
        );
    }
}
