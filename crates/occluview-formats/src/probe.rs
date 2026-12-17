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
    let magic = crate::strip_utf8_bom(magic);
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

    if let Some(ext) = extension
        && let Some(kind) = by_extension(ext)
    {
        return Ok(kind);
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
mod tests;
