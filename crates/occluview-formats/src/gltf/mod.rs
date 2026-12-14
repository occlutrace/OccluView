//! GLB reader for a glTF 2.0 subset: the default scene, node transforms,
//! triangle primitives with POSITION, optional NORMAL/COLOR_0/TEXCOORD_0
//! and integer indices, and one embedded base-color texture.
//!
//! Only the binary GLB container is read. Buffers and images must be embedded in
//! the BIN chunk; sparse accessors, animation, skinning, morph targets, required
//! extensions and non-triangle primitive modes are rejected.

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

/// Read a GLB into a [`Mesh`]; fails on bad signature, malformed JSON, truncation or invalid data.
///
/// The memory estimate covers the source, metadata and the largest decoded
/// primitive; a decoded base-color texture is bounded separately by the texture decoder.
///
/// # Errors
/// Returns [`FormatError`] when the GLB is rejected or its memory estimate exceeds the import budget.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(estimate_peak_bytes(bytes, 0)?)?;
    read_admitted(bytes)
}

/// Decode a GLB whose memory estimate the caller has already checked.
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
