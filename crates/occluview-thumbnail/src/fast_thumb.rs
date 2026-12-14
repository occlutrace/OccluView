//! Decimating thumbnail readers for binary STL, OBJ, and point-cloud PLY. Each
//! returns a small welded or sampled surrogate rather than the full mesh; surface
//! PLYs, ASCII STL, and other formats stay with the canonical readers.

// Scalar decoding casts between integer widths; geometry helpers use x/y/z and a/b/c.
#![allow(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use std::path::Path;

mod cluster;
mod obj;
mod ply;
mod stl;

use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_formats::dispatch::{read_file_bytes, read_file_bytes_with_limit};
use occluview_formats::stl::ascii as stl_ascii;
use occluview_formats::FormatKind;

use crate::thumbnail_format::infer_thumbnail_format;

use obj::fast_obj_thumbnail_mesh;
use ply::fast_ply_thumbnail_mesh;
use stl::fast_binary_stl_thumbnail_mesh;

/// Read a thumbnail mesh, inferring the format from the content and file extension.
/// Returns `None` when inference fails, the format is not handled here, or no surrogate
/// can be built.
pub fn try_read_fast_thumbnail_mesh(extension: Option<&str>, bytes: &[u8]) -> Option<Mesh> {
    let kind = infer_thumbnail_format(extension, bytes).ok()?;
    try_read_fast_thumbnail_mesh_for_kind(kind, bytes)
}

/// Read a thumbnail mesh for a known format. Returns `None` when the format is not
/// handled here or no surrogate can be built.
pub fn try_read_fast_thumbnail_mesh_for_kind(kind: FormatKind, bytes: &[u8]) -> Option<Mesh> {
    match kind {
        FormatKind::Stl => {
            if stl_ascii::looks_like_ascii(bytes) {
                None
            } else {
                fast_binary_stl_thumbnail_mesh(bytes).ok()
            }
        }
        FormatKind::Obj => fast_obj_thumbnail_mesh(bytes)
            .ok()
            .filter(|mesh| !mesh.vertices().is_empty()),
        // Faceless point clouds only. Surface PLYs go to the full reader.
        FormatKind::Ply => fast_ply_thumbnail_mesh(bytes)
            .ok()
            .filter(|mesh| !mesh.vertices().is_empty()),
        _ => None,
    }
}

/// File-backed fast path; `limit` is the largest accepted file length in bytes.
pub fn try_read_fast_thumbnail_mesh_from_file_with_limit(path: &Path, limit: u64) -> Option<Mesh> {
    let file_bytes = read_file_bytes_with_limit(path, limit).ok()?;
    try_read_fast_thumbnail_mesh(Some(file_bytes.extension()), file_bytes.as_slice())
}

/// File-backed fast path with the default import byte limit.
pub fn try_read_fast_thumbnail_mesh_from_file(path: &Path) -> Option<Mesh> {
    let file_bytes = read_file_bytes(path).ok()?;
    try_read_fast_thumbnail_mesh(Some(file_bytes.extension()), file_bytes.as_slice())
}

/// OBJ and PLY color tokens are byte values in `0..=255` or normalized floats in `0.0..=1.0`.
fn parse_color_channel(token: &str) -> Option<u8> {
    if let Ok(value) = token.parse::<i32>() {
        return Some(value.clamp(0, 255) as u8);
    }
    let value = token.parse::<f32>().ok()?;
    Some((value.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Push `vertex` unless a coordinate is non-finite.
fn push_finite_point(builder: &mut MeshBuilder, vertex: Vertex) {
    if vertex.position.iter().all(|value| value.is_finite()) {
        builder.push_vertex(vertex);
    }
}

#[cfg(test)]
mod tests;
