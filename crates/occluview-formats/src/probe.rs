//! Format detection from the optional extension and the leading bytes.
//!
//! [`probe`] checks content first: a UTF-8 BOM is ignored; an exact binary STL length,
//! `glTF` or ZIP magic, a PLY signature, `OFF`, a `solid` prefix, or a leading JSON object
//! give the kind without the extension. The extension is consulted only when no signature
//! matches, and [`FormatKind::Threemf`] is recognized but not read by this build.

use crate::error::FormatError;

/// Mesh container format; a kind may still be deferred by the importer.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FormatKind {
    /// ASCII or binary STL.
    Stl,
    /// ASCII or binary PLY.
    Ply,
    /// Wavefront OBJ text.
    Obj,
    /// glTF JSON or the GLB binary container.
    Gltf,
    /// Recognized but not read by this build.
    Threemf,
    /// OFF polygon mesh.
    Off,
}

/// Map a lowercase extension to its format; `None` when unknown.
#[must_use]
pub fn by_extension(ext: &str) -> Option<FormatKind> {
    match ext {
        "stl" => Some(FormatKind::Stl),
        "ply" => Some(FormatKind::Ply),
        "obj" => Some(FormatKind::Obj),
        "gltf" | "glb" => Some(FormatKind::Gltf),
        "3mf" => Some(FormatKind::Threemf),
        "off" => Some(FormatKind::Off),
        _ => None,
    }
}

/// Detect the format, preferring `magic` over `extension`; binary STL matches only
/// when `magic` is the whole file, and `extension` is lowercase without a leading dot.
///
/// # Errors
/// Returns [`FormatError::Unsupported`] when neither names a known format.
pub fn probe(extension: Option<&str>, magic: &[u8]) -> Result<FormatKind, FormatError> {
    // A binary STL header is arbitrary bytes and may start with the BOM bytes.
    if crate::stl::binary_layout_matches(magic) {
        return Ok(FormatKind::Stl);
    }
    let magic = magic.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(magic);
    if crate::stl::binary_layout_matches(magic) {
        return Ok(FormatKind::Stl);
    }

    if magic.len() >= 4 {
        if &magic[..4] == b"glTF" {
            return Ok(FormatKind::Gltf);
        }
        if magic[..4] == [0x50, 0x4B, 0x03, 0x04] {
            return Ok(FormatKind::Threemf);
        }
    }
    if magic.starts_with(b"ply\n")
        || magic.starts_with(b"ply\r\n")
        || magic.starts_with(b"ply\t")
        || magic.starts_with(b"ply ")
    {
        return Ok(FormatKind::Ply);
    }
    if magic.starts_with(b"OFF") {
        return Ok(FormatKind::Off);
    }
    if magic
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"solid"))
    {
        // A binary header may also start with `solid`; the reader disambiguates.
        return Ok(FormatKind::Stl);
    }
    if magic.get(first_non_whitespace(magic, 0)) == Some(&b'{') {
        return Ok(FormatKind::Gltf);
    }

    if let Some(ext) = extension {
        if let Some(kind) = by_extension(ext) {
            return Ok(kind);
        }
    }

    Err(FormatError::Unsupported {
        extension: extension.unwrap_or("").to_string(),
    })
}

#[must_use]
fn first_non_whitespace(bytes: &[u8], mut pos: usize) -> usize {
    while bytes.get(pos).is_some_and(u8::is_ascii_whitespace) {
        pos += 1;
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_map_covers_v1_formats() {
        assert_eq!(by_extension("stl"), Some(FormatKind::Stl));
        assert_eq!(by_extension("STL"), None);
        assert_eq!(by_extension("ply"), Some(FormatKind::Ply));
        assert_eq!(by_extension("obj"), Some(FormatKind::Obj));
        assert_eq!(by_extension("gltf"), Some(FormatKind::Gltf));
        assert_eq!(by_extension("glb"), Some(FormatKind::Gltf));
        assert_eq!(by_extension("off"), Some(FormatKind::Off));
        assert_eq!(by_extension("3mf"), Some(FormatKind::Threemf));
        assert_eq!(by_extension("foo"), None);
    }

    #[test]
    fn probe_glb_magic_wins_without_extension() {
        let magic = b"glTF\x02\x00\x00\x00";
        assert_eq!(probe(None, magic).unwrap(), FormatKind::Gltf);
    }

    #[test]
    fn probe_ply_magic() {
        assert_eq!(
            probe(None, b"ply\nformat ascii 1.0\n").unwrap(),
            FormatKind::Ply
        );
    }

    #[test]
    fn probe_3mf_zip_magic() {
        let magic = [0x50, 0x4B, 0x03, 0x04, 0x00, 0x00];
        assert_eq!(probe(None, &magic).unwrap(), FormatKind::Threemf);
    }

    #[test]
    fn probe_recognizes_ascii_stl_solid_magic() {
        assert_eq!(
            probe(None, b"solid example\nfacet normal 0 0 1\n").unwrap(),
            FormatKind::Stl
        );
    }

    #[test]
    fn probe_recognizes_off_magic() {
        assert_eq!(probe(None, b"OFF\n3 1 0\n").unwrap(), FormatKind::Off);
    }

    #[test]
    fn probe_recognizes_json_after_leading_whitespace() {
        assert_eq!(
            probe(None, b" \n\t{\"asset\": {}}").unwrap(),
            FormatKind::Gltf
        );
    }

    #[test]
    fn probe_falls_back_to_extension_when_magic_silent() {
        let magic = [0u8; 100];
        assert!(
            probe(None, &magic).is_err(),
            "the fixture must not match any signature"
        );
        assert_eq!(probe(Some("stl"), &magic).unwrap(), FormatKind::Stl);
    }

    #[test]
    fn probe_returns_unsupported_for_unknown() {
        assert!(probe(Some("xyz"), &[1, 2, 3, 4]).is_err());
    }

    #[test]
    fn probe_detects_binary_stl_with_arbitrary_header() {
        let mut header = [0u8; 80];
        let label = b"OccluTrace Native binary STL";
        header[..label.len()].copy_from_slice(label);
        let bytes = occluview_core::test_support::binary_stl_with_header(&header, &[[0.0; 12]]);
        assert_eq!(
            probe(Some("ply"), &bytes).unwrap(),
            FormatKind::Stl,
            "magic-first must beat the .ply extension"
        );
    }

    #[test]
    fn probe_detects_binary_stl_whose_header_starts_with_bom_bytes() {
        let mut header = [0u8; 80];
        header[..3].copy_from_slice(&[0xEF, 0xBB, 0xBF]);
        let bytes = occluview_core::test_support::binary_stl_with_header(&header, &[[0.0; 12]]);
        assert_eq!(
            probe(Some("ply"), &bytes).unwrap(),
            FormatKind::Stl,
            "the raw 80-byte header may begin with BOM bytes"
        );
    }

    #[test]
    fn probe_detects_bom_prefixed_binary_stl_before_a_wrong_extension() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(&occluview_core::test_support::binary_stl(&[[0.0; 12]]));
        assert_eq!(
            probe(Some("ply"), &bytes).unwrap(),
            FormatKind::Stl,
            "magic-first must beat the .ply extension"
        );
    }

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
    fn probe_recognizes_uppercase_ascii_stl_solid_magic() {
        assert_eq!(
            probe(None, b"SOLID name\nfacet normal 0 0 1\n").unwrap(),
            FormatKind::Stl
        );
    }
}
