//! GLB reader for the glTF 2.0 subset used by the viewer.
//!
//! Triangles with `POSITION`, optional `NORMAL`/`COLOR_0`/`TEXCOORD_0` and
//! `UINT`/`USHORT`/`UBYTE` indices. External `.gltf`, buffers and images are out.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

pub(crate) mod glb;
pub(crate) mod schema;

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

use crate::error::FormatError;
use occluview_core::Mesh;

pub(crate) use admission::estimate_peak_bytes;

/// Read a GLB from raw bytes into a [`Mesh`], failing on a bad signature,
/// malformed JSON, truncation, an over-budget estimate, or invalid mesh data.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(estimate_peak_bytes(bytes, 0)?)?;
    read_admitted(bytes)
}

pub(crate) fn read_admitted(bytes: &[u8]) -> Result<Mesh, FormatError> {
    if !bytes.starts_with(b"glTF") {
        return Err(FormatError::BadSignature {
            format: "glTF",
            offset: 0,
        });
    }
    let (json_bytes, bin_chunk) = glb::split(bytes)?;
    let doc: schema::Document =
        serde_json::from_slice(&json_bytes).map_err(|e| FormatError::Malformed {
            format: "glTF",
            offset: 0,
            reason: format!("invalid JSON: {e}"),
        })?;
    reader::read_doc(&doc, bin_chunk)
}
