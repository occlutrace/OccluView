use std::path::Path;

use glam::Vec3;
use occluview_core::Mesh;
use occluview_formats::dispatch::{
    FileBytes, LoadedMesh, OpenedFileBytes, dispatch_by_kind_loaded,
    dispatch_file_bytes_loaded_shaded_with_companions, read_opened_file_bytes_with_limit,
};
use occluview_formats::{FormatError, FormatKind, MeshShading};

use crate::fast_thumb::try_read_fast_thumbnail_mesh_for_kind;
use crate::fidelity::THUMBNAIL_FULL_FIDELITY_FILE_BYTES;
use crate::thumbnail_format::infer_thumbnail_format;

use super::{
    MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES, ThumbnailError, cache,
    input_too_large_error,
};

/// Thumbnail meshes keep the normals the file wrote: reconstructing them costs
/// most of a read and the difference is not visible at thumbnail size.
const THUMBNAIL_SHADING: MeshShading = MeshShading::AsWritten;

// At or below the cutoff the canonical reader is preferred, above it the
// decimating `fast_thumb` reader; each falls back when its mesh is not
// renderable. `crate::fidelity` owns the cutoff table (memory, not time).

fn reject_oversize_input(bytes: &[u8]) -> Result<(), ThumbnailError> {
    if bytes.len() > MAX_THUMBNAIL_INPUT_BYTES {
        return Err(input_too_large_error(bytes.len()));
    }
    Ok(())
}

pub(super) fn load_thumbnail_mesh_from_bytes(
    extension: Option<&str>,
    bytes: &[u8],
) -> Result<Mesh, ThumbnailError> {
    reject_oversize_input(bytes)?;
    let kind = infer_thumbnail_format(extension, bytes)?;
    load_thumbnail_mesh_from_bytes_kind(kind, bytes)
}

/// Load bytes already accepted by the input size cap; `kind` overrides inference.
pub(super) fn load_thumbnail_mesh_from_bytes_kind(
    kind: FormatKind,
    bytes: &[u8],
) -> Result<Mesh, ThumbnailError> {
    select_thumbnail_mesh(
        bytes.len() as u64 <= THUMBNAIL_FULL_FIDELITY_FILE_BYTES,
        || dispatch_by_kind_loaded(kind, bytes, THUMBNAIL_SHADING),
        || try_read_fast_thumbnail_mesh_for_kind(kind, bytes),
    )
}

pub(super) fn load_thumbnail_mesh_from_file(
    path: &Path,
    metadata: cache::ThumbnailFileMetadata,
) -> Result<Mesh, ThumbnailError> {
    if metadata.byte_len > MAX_THUMBNAIL_FILE_BYTES as u64 {
        return Err(cache::file_too_large_error(
            usize::try_from(metadata.byte_len).unwrap_or(usize::MAX),
        ));
    }
    let source = read_opened_file_bytes_with_limit(path, MAX_THUMBNAIL_FILE_BYTES as u64)?;
    let file_bytes = source.file_bytes();
    let kind = infer_thumbnail_format(Some(file_bytes.extension()), file_bytes.as_slice())?;
    load_thumbnail_mesh_from_opened_file(path, &source, kind)
}

pub(super) fn load_thumbnail_mesh_from_opened_file(
    path: &Path,
    source: &OpenedFileBytes,
    kind: FormatKind,
) -> Result<Mesh, ThumbnailError> {
    let file_bytes = source.file_bytes();
    let bytes = file_bytes.as_slice();
    if bytes.len() > MAX_THUMBNAIL_FILE_BYTES {
        return Err(cache::file_too_large_error(bytes.len()));
    }
    select_thumbnail_mesh(
        bytes.len() as u64 <= THUMBNAIL_FULL_FIDELITY_FILE_BYTES,
        || dispatch_file_bytes_loaded_shaded_with_companions(path, file_bytes, THUMBNAIL_SHADING),
        || try_read_fast_thumbnail_mesh_for_kind(kind, bytes),
    )
}

pub(super) fn thumbnail_format_kind_from_file_bytes(
    file_bytes: &FileBytes,
) -> Result<FormatKind, ThumbnailError> {
    infer_thumbnail_format(Some(file_bytes.extension()), file_bytes.as_slice()).map_err(Into::into)
}

/// Pick the mesh to render: try the preferred reader first, fall back to the other
/// source when it yields drawable geometry, and return the canonical reader's error
/// when neither does.
fn select_thumbnail_mesh(
    prefer_full: bool,
    full: impl FnOnce() -> Result<LoadedMesh, FormatError>,
    fast: impl FnOnce() -> Option<Mesh>,
) -> Result<Mesh, ThumbnailError> {
    if prefer_full {
        match full() {
            Ok(loaded) if thumbnail_mesh_is_renderable(&loaded.mesh) => return Ok(loaded.mesh),
            full_result => {
                if let Some(mesh) = fast() {
                    if thumbnail_mesh_is_renderable(&mesh) {
                        return Ok(mesh);
                    }
                }
                return match full_result {
                    Err(error) => Err(error.into()),
                    Ok(loaded) => Err(non_renderable_thumbnail_error(loaded.kind).into()),
                };
            }
        }
    }

    if let Some(mesh) = fast() {
        if thumbnail_mesh_is_renderable(&mesh) {
            return Ok(mesh);
        }
    }
    let loaded = full()?;
    if thumbnail_mesh_is_renderable(&loaded.mesh) {
        Ok(loaded.mesh)
    } else {
        Err(non_renderable_thumbnail_error(loaded.kind).into())
    }
}

/// True if `mesh` has finite, non-empty bounds and at least one triangle with
/// nonzero area; point clouds only need a nonzero extent.
fn thumbnail_mesh_is_renderable(mesh: &Mesh) -> bool {
    if mesh.vertices().is_empty() {
        return false;
    }
    let bbox = mesh.bbox_cached();
    let extent = bbox.size();
    if bbox.is_empty() || !extent.is_finite() {
        return false;
    }
    if mesh.is_point_cloud() {
        return extent.max_element() > 0.0;
    }
    // A 2D bbox is not enough: an all-degenerate soup rasterizes to nothing.
    mesh_has_drawable_triangle(mesh)
}

fn mesh_has_drawable_triangle(mesh: &Mesh) -> bool {
    let vertices = mesh.vertices();
    for triangle in mesh.indices().as_chunks::<3>().0 {
        let a = Vec3::from_array(vertices[triangle[0] as usize].position).as_dvec3();
        let b = Vec3::from_array(vertices[triangle[1] as usize].position).as_dvec3();
        let c = Vec3::from_array(vertices[triangle[2] as usize].position).as_dvec3();
        if a.is_finite()
            && b.is_finite()
            && c.is_finite()
            && (b - a).cross(c - a).length_squared() > 0.0
        {
            return true;
        }
    }
    false
}

/// Corrupt-file error for a recognized format with no renderable geometry.
/// Offset 0: no single record is at fault; every triangle is degenerate or non-finite.
fn non_renderable_thumbnail_error(kind: FormatKind) -> FormatError {
    let format = match kind {
        FormatKind::Stl => "STL",
        FormatKind::Obj => "OBJ",
        FormatKind::Ply => "PLY",
        FormatKind::Gltf => "glTF",
        FormatKind::Threemf => "3MF",
        FormatKind::Off => "OFF",
    };
    FormatError::Malformed {
        format,
        offset: 0,
        reason: "no renderable geometry (all triangles degenerate or non-finite)".to_string(),
    }
}
