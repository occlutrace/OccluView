//! Thumbnail-specific format inference.

use occluview_formats::{FormatError, FormatKind, probe};

/// Infer the file format for a thumbnail render, including pathless streams and
/// OBJ, which has no magic.
///
/// # Errors
/// Returns [`FormatError::Unsupported`] for unknown or deferred thumbnail formats.
pub fn infer_thumbnail_format(
    extension: Option<&str>,
    bytes: &[u8],
) -> Result<FormatKind, FormatError> {
    let extension = extension
        .map(normalize_extension)
        .filter(|ext| !ext.is_empty());
    if bytes.starts_with(b"glTF") {
        return Ok(FormatKind::Gltf);
    }
    if is_zip_magic(bytes) {
        return unsupported("3mf");
    }
    if matches!(extension.as_deref(), Some("3mf")) {
        return unsupported("3mf");
    }
    if matches!(extension.as_deref(), Some("gltf")) {
        return unsupported("gltf");
    }
    match probe(extension.as_deref(), bytes) {
        Ok(FormatKind::Threemf) => unsupported("3mf"),
        Ok(FormatKind::Gltf) if !bytes.starts_with(b"glTF") => unsupported("gltf"),
        Ok(kind) => Ok(kind),
        // Only ask the text probe when the shared probe has no answer: a binary
        // STL header must not be read as OBJ.
        Err(error) => {
            if looks_like_obj_text(bytes) {
                return Ok(FormatKind::Obj);
            }
            Err(error)
        }
    }
}

fn normalize_extension(extension: &str) -> String {
    extension.trim_start_matches('.').to_ascii_lowercase()
}

fn unsupported(extension: &str) -> Result<FormatKind, FormatError> {
    Err(FormatError::Unsupported {
        extension: extension.to_string(),
    })
}

fn is_zip_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[..4] == [0x50, 0x4B, 0x03, 0x04]
}

/// Whether the first meaningful line is an OBJ record. Reads a bounded window,
/// so cost is independent of file size.
fn looks_like_obj_text(bytes: &[u8]) -> bool {
    // A record line in a real OBJ is short; anything longer is not one.
    const MAX_RECORD_BYTES: usize = 4096;
    // Splitting a newline-free input is linear, so the probe reads a bounded window.
    const PROBE_WINDOW_BYTES: usize = 64 * 1024;

    let window = &bytes[..bytes.len().min(PROBE_WINDOW_BYTES)];
    for line in window.split(|byte| *byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let line = &line[..line.len().min(MAX_RECORD_BYTES)];
        let text = String::from_utf8_lossy(line);
        let text = text.trim_start().trim_start_matches('\u{feff}');
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        return is_obj_record(text);
    }
    false
}

fn is_obj_record(line: &str) -> bool {
    matches!(
        line.split_ascii_whitespace().next(),
        Some(
            "v" | "vn"
                | "vt"
                | "f"
                | "o"
                | "g"
                | "s"
                | "usemtl"
                | "mtllib"
                | "newmtl"
                | "vp"
                | "bevel"
                | "cstype"
                | "deg"
                | "curv"
                | "curv2"
                | "surf"
                | "parm"
                | "trim"
                | "hole"
                | "scrv"
                | "sp"
                | "end"
                | "con"
                | "bmat"
                | "step"
        )
    )
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod agreement_tests;
