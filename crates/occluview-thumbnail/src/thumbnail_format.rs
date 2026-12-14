//! Format inference for thumbnail and preview input.
//!
//! The format probe is narrowed to the formats this build reads: 3MF packages and
//! glTF JSON are rejected, while bytes that start with the GLB magic are kept. Text
//! the probe does not recognize is accepted as OBJ when its first non-comment line
//! starts with an OBJ statement keyword.

use occluview_formats::{FormatError, FormatKind, probe};

/// Infer the format of a thumbnail render from an optional extension and bytes.
///
/// `extension` may be uppercase and may start with a dot; it is normalized before the
/// probe. `bytes` is the whole file, because binary STL is recognized by exact size.
///
/// A [`FormatKind::Gltf`] result means the bytes start with the GLB magic.
///
/// # Errors
/// [`FormatError::Unsupported`] when the probe finds no format and the text does not
/// look like OBJ, and for 3MF and JSON glTF, which no thumbnail reader accepts.
pub fn infer_thumbnail_format(
    extension: Option<&str>,
    bytes: &[u8],
) -> Result<FormatKind, FormatError> {
    let extension = extension
        .map(normalize_extension)
        .filter(|ext| !ext.is_empty());
    match probe(extension.as_deref(), bytes) {
        Ok(FormatKind::Threemf) => unsupported("3mf"),
        Ok(FormatKind::Gltf) if !bytes.starts_with(b"glTF") => unsupported("gltf"),
        Ok(kind) => Ok(kind),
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

/// Whether the first non-comment line starts with an OBJ statement keyword;
/// only the first 64 KiB of input and 4096 bytes of that line are decoded.
fn looks_like_obj_text(bytes: &[u8]) -> bool {
    const MAX_RECORD_BYTES: usize = 4096;
    const PROBE_WINDOW_BYTES: usize = 64 * 1024;

    let window = &bytes[..bytes.len().min(PROBE_WINDOW_BYTES)];
    for line in window.split(|byte| *byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let line = &line[..line.len().min(MAX_RECORD_BYTES)];
        let text = String::from_utf8_lossy(line);
        let text = text.trim_start_matches(|c: char| c == '\u{feff}' || c.is_whitespace());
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
