//! Decimating thumbnail readers for binary STL, OBJ, and point-cloud PLY; other
//! formats use the canonical readers.

#![allow(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    reason = "scalar decoding casts between integer widths and geometry helpers use x/y/z and a/b/c"
)]

mod cluster;
mod obj;
mod ply;
pub(crate) mod stl;

use std::path::Path;

use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_formats::FormatKind;
use occluview_formats::dispatch::{MAX_IMPORT_BYTES, read_file_bytes_with_limit};
use occluview_formats::stl::{ascii as stl_ascii, binary_layout_matches};

use crate::thumbnail_format::infer_thumbnail_format;

use obj::fast_obj_thumbnail_mesh;
use ply::fast_ply_thumbnail_mesh;
use stl::fast_binary_stl_thumbnail_mesh;

/// Read a thumbnail mesh from content and extension; `None` on any decline or failure.
pub fn try_read_fast_thumbnail_mesh(extension: Option<&str>, bytes: &[u8]) -> Option<Mesh> {
    let kind = infer_thumbnail_format(extension, bytes).ok()?;
    try_read_fast_thumbnail_mesh_for_kind(kind, bytes)
}

/// Read a thumbnail mesh for a known format; `None` on any decline or failure.
pub fn try_read_fast_thumbnail_mesh_for_kind(kind: FormatKind, bytes: &[u8]) -> Option<Mesh> {
    match kind {
        FormatKind::Stl => {
            // A binary header is arbitrary bytes and may itself start with BOM bytes.
            if binary_layout_matches(bytes) {
                return fast_binary_stl_thumbnail_mesh(bytes).ok();
            }
            let stripped = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            if binary_layout_matches(stripped) {
                fast_binary_stl_thumbnail_mesh(stripped).ok()
            } else if stl_ascii::looks_like_ascii(stripped) {
                None
            } else {
                // No layout matches, so the leading bytes are the header, BOM and all.
                fast_binary_stl_thumbnail_mesh(bytes).ok()
            }
        }
        FormatKind::Obj => fast_obj_thumbnail_mesh(bytes)
            .ok()
            .filter(|mesh| !mesh.vertices().is_empty()),
        FormatKind::Ply => fast_ply_thumbnail_mesh(bytes)
            .ok()
            .filter(|mesh| !mesh.vertices().is_empty()),
        _ => None,
    }
}

fn try_read_fast_thumbnail_mesh_from_file_with_limit(path: &Path, limit: u64) -> Option<Mesh> {
    let file_bytes = read_file_bytes_with_limit(path, limit).ok()?;
    try_read_fast_thumbnail_mesh(Some(file_bytes.extension()), file_bytes.as_slice())
}

/// File-backed fast path with the default import byte limit.
pub fn try_read_fast_thumbnail_mesh_from_file(path: &Path) -> Option<Mesh> {
    try_read_fast_thumbnail_mesh_from_file_with_limit(path, MAX_IMPORT_BYTES)
}

fn parse_color_channel(token: &str) -> Option<u8> {
    if let Ok(value) = token.parse::<i32>() {
        return Some(value.clamp(0, 255) as u8);
    }
    let value = token.parse::<f32>().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some((value.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn push_finite_point(builder: &mut MeshBuilder, vertex: Vertex) {
    if vertex.position.iter().all(|value| value.is_finite()) {
        builder.push_vertex(vertex);
    }
}

#[cfg(test)]
mod tests;
