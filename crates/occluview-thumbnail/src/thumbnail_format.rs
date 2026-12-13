//! Thumbnail-specific format inference.

use occluview_formats::{FormatError, FormatKind, probe};

/// Infer the file format for a thumbnail render.
///
/// Handles pathless streams: the shared probe covers magic bytes, and a
/// conservative text probe covers OBJ, which has no magic.
///
/// # Errors
/// Returns [`FormatError::Unsupported`] for unknown or deferred thumbnail
/// formats, and propagates probe errors from `occluview-formats`.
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
        // STL's 80-byte header is free-form text and must not be read as OBJ.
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

/// Whether the first meaningful line is an OBJ record.
///
/// Only the first 64 KiB and each line's first 4 KiB are decoded, so cost is
/// independent of file size; this runs on Explorer's own thread outside the
/// six-second deadline, where a 94 MB STL cost 796 ms and 165 MB.
fn looks_like_obj_text(bytes: &[u8]) -> bool {
    // A record line in a real OBJ is short; anything longer is not one.
    const MAX_RECORD_BYTES: usize = 4096;
    // The whole probe reads at most this much: splitting on newlines over the
    // full input is linear when it holds none, which is what a flat binary STL
    // looks like. A text OBJ's first record is in the first few hundred bytes.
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
