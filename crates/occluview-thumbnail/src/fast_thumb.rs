//! Decimating thumbnail readers for binary STL, OBJ, and point-cloud PLY.
//!
//! The thumbnail pipeline calls these readers for inputs above its full-fidelity
//! cutoff, or when the canonical reader yields no renderable mesh. Each reader
//! returns a small surrogate, welded triangles or sampled points, rather than the
//! full mesh. Surface PLYs, ASCII STL, and every other format are left to the
//! canonical readers. A failure returns `None` so the caller can fall back.

#![allow(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]
#![cfg_attr(test, allow(clippy::expect_used))]

use std::cmp::Ordering;

mod cluster;
mod obj;
mod ply;
mod stl;

use crate::thumbnail_format::infer_thumbnail_format;
use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_formats::dispatch::{read_file_bytes, read_file_bytes_with_limit};
use occluview_formats::ply::header::{self, Format as PlyFormat, Property, ScalarType};
use occluview_formats::stl::ascii as stl_ascii;
use occluview_formats::FormatError;
use occluview_formats::FormatKind;
use std::path::Path;

use cluster::{
    CLUSTER_GRID_CELLS, FAST_POINT_CLOUD_TARGET, ROBUST_BOUNDS_SAMPLE_LIMIT, RobustBoundsSampler,
    SurfaceGridCluster, sample_stride,
};
use obj::fast_obj_thumbnail_mesh;
use ply::fast_ply_thumbnail_mesh;
use stl::fast_binary_stl_thumbnail_mesh;

const STL_HEADER_SIZE: usize = 80;
const STL_COUNT_SIZE: usize = 4;
const STL_TRIANGLE_SIZE: usize = 50;
const STL_FIRST_TRIANGLE_OFFSET: usize = STL_HEADER_SIZE + STL_COUNT_SIZE;

/// Read a thumbnail mesh, inferring the format from the content and file extension.
/// Returns `None` when inference fails, the format is not handled here, or no
/// surrogate can be built.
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
        FormatKind::Obj => fast_obj_thumbnail_mesh(bytes).ok(),
        // Faceless point clouds only. Surface PLYs go to the full reader.
        FormatKind::Ply => fast_ply_thumbnail_mesh(bytes)
            .ok()
            .filter(|mesh| !mesh.vertices().is_empty()),
        _ => None,
    }
}

/// File-backed fast path. `limit` is the largest accepted file length in bytes, and a
/// larger file returns `None`.
pub fn try_read_fast_thumbnail_mesh_from_file_with_limit(path: &Path, limit: u64) -> Option<Mesh> {
    let file_bytes = read_file_bytes_with_limit(path, limit).ok()?;
    try_read_fast_thumbnail_mesh(Some(file_bytes.extension()), file_bytes.as_slice())
}

/// File-backed fast path with the default import byte limit.
pub fn try_read_fast_thumbnail_mesh_from_file(path: &Path) -> Option<Mesh> {
    let file_bytes = read_file_bytes(path).ok()?;
    try_read_fast_thumbnail_mesh(Some(file_bytes.extension()), file_bytes.as_slice())
}

#[cfg(test)]
mod tests;
