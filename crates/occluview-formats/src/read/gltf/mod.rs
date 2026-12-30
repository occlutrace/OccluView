//! glTF 2.0 GLB reader; JSON `.gltf` files are deferred by dispatch.

#![allow(
    clippy::cast_possible_truncation,
    reason = "casts are clamped, memory-bounded, or used only for bounds-checked lookups"
)]

pub(crate) mod glb;
mod schema;

mod accessor;
mod admission;
mod error;
mod primitive;
mod reader;
mod retained_bytes;
mod scene;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
mod texture;

use occluview_core::Mesh;

use crate::error::FormatError;

pub(crate) use admission::estimate_peak_bytes;

/// Read a GLB into a [`Mesh`].
///
/// # Errors
/// Returns [`FormatError`] when the GLB is rejected or exceeds the memory budget.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    crate::support::memory::check_estimate(crate::support::memory::estimate_file_peak_bytes(
        crate::probe::FormatKind::Gltf,
        bytes,
        0,
    )?)?;
    read_admitted(bytes)
}

pub(crate) fn read_admitted(bytes: &[u8]) -> Result<Mesh, FormatError> {
    // The probe ignores a UTF-8 BOM before the magic, so the reader does too.
    let bytes = crate::strip_utf8_bom(bytes);
    if !bytes.starts_with(b"glTF") {
        return Err(FormatError::BadSignature {
            format: "glTF",
            offset: 0,
        });
    }
    let (json_bytes, bin_chunk) = glb::split(bytes)?;
    let doc: schema::Document =
        serde_json::from_slice(json_bytes).map_err(|_| error::malformed("invalid JSON"))?;
    reader::read_doc(&doc, bin_chunk, bytes.len())
}
