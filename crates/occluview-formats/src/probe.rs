//! Format detection by extension + magic bytes.

use crate::error::FormatError;

/// The kind of format detected for a file.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FormatKind {
    Stl,
    Ply,
    Obj,
    /// JSON or binary glTF 2.0.
    Gltf,
    Threemf,
    /// Object File Format (Princeton).
    Off,
}

/// Map a file extension (lowercase, no dot) to a [`FormatKind`].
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

/// Detect the format, preferring `magic` over `extension`. `magic` must be the
/// whole file: binary STL is recognised by exact size.
///
/// # Errors
/// [`FormatError::Unsupported`] when neither matches.
pub fn probe(extension: Option<&str>, magic: &[u8]) -> Result<FormatKind, FormatError> {
    // A binary STL header is free-form and may begin with a BOM, so strip it
    // only for the text signatures.
    let text_magic = magic.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(magic);

    if crate::stl::binary_layout_matches(magic) {
        return Ok(FormatKind::Stl);
    }
    let magic = text_magic;

    if magic.len() >= 4 {
        if &magic[..4] == b"glTF" {
            return Ok(FormatKind::Gltf);
        }
        // ZIP local-file magic, used by 3MF.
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
    if magic.starts_with(b"solid") {
        // Binary STL headers may also start with `solid`; the reader disambiguates.
        return Ok(FormatKind::Stl);
    }
    // glTF JSON: optional leading whitespace before the opening brace.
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
    fn probe_falls_back_to_extension_when_magic_silent() {
        let magic = [0u8; 84];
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
    fn binary_layout_matches_size_formula() {
        let mut bytes = occluview_core::test_support::binary_stl(&[[0.0; 12]; 3]);
        assert!(crate::stl::binary_layout_matches(&bytes));

        bytes.pop();
        assert!(!crate::stl::binary_layout_matches(&bytes));

        assert!(!crate::stl::binary_layout_matches(&[0u8; 10]));

        // A count of `u32::MAX` implies more triangles than any file holds.
        let mut bad = vec![0u8; 84];
        bad[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!crate::stl::binary_layout_matches(&bad));
    }
}
