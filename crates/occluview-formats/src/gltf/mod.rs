//! GLB reader for a glTF 2.0 subset: default scene, node transforms, triangle
//! primitives, one embedded base-color texture. Only binary GLB is read; sparse
//! accessors, animation, skinning and morph targets are rejected.

#![allow(
    clippy::cast_possible_truncation,
    reason = "casts are clamped, memory-bounded, or used only for bounds-checked lookups"
)]

pub(crate) mod glb;
mod schema;

mod accessor;
mod admission;
mod error;
mod retained_bytes;
mod primitive;
mod reader;
mod scene;
#[cfg(test)]
mod tests;
mod texture;

use occluview_core::Mesh;

use crate::error::FormatError;

pub(crate) use admission::estimate_peak_bytes;

/// Read a GLB into a [`Mesh`].
/// # Errors
/// Returns [`FormatError`] when the GLB is rejected or exceeds the memory budget.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(estimate_peak_bytes(bytes, 0)?)?;
    read_admitted(bytes)
}

/// Decode a GLB without a budget check; the caller must admit its peak estimate first.
pub(crate) fn read_admitted(bytes: &[u8]) -> Result<Mesh, FormatError> {
    if !bytes.starts_with(b"glTF") {
        return Err(FormatError::BadSignature {
            format: "glTF",
            offset: 0,
        });
    }
    let (json_bytes, bin_chunk) = glb::split(bytes)?;
    let doc: schema::Document = serde_json::from_slice(json_bytes)
        .map_err(|error| error::malformed(&format!("invalid JSON: {error}")))?;
    reader::read_doc(&doc, bin_chunk)
}
