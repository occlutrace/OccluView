//! GLB reader for the glTF 2.0 subset used by the viewer.
//!
//! Supported vertex data: `POSITION` (FLOAT VEC3), optional `NORMAL`,
//! `COLOR_0` and `TEXCOORD_0`, and `UINT`/`USHORT`/`UBYTE` indices. Primitive
//! mode 4 (triangles) only. External `.gltf` JSON and separate buffer or image
//! URIs are out of scope; adding them requires the path-traversal protection
//! described in SECURITY.md, not just parsing.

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

/// Read a GLB from raw bytes into a [`Mesh`].
///
/// # Errors
/// - [`FormatError::MemoryBudgetExceeded`] for an estimate over the import budget.
/// - [`FormatError::BadSignature`] if not a GLB.
/// - [`FormatError::Malformed`] for invalid JSON or an unsupported feature.
/// - [`FormatError::Truncated`] for a buffer view past the end of the BIN chunk.
/// - [`FormatError::Core`] for mesh validation (`IndexOutOfRange`,
///   `MeshOutgrewItsSource`, `Geometry`).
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
