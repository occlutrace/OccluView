//! Thumbnail mesh loading, format dispatch, fast paths, and renderability checks.

use std::path::Path;

use glam::Vec3;
use occluview_core::Mesh;
use occluview_formats::dispatch::{
    FileBytes, LoadedMesh, OpenedFileBytes, dispatch_by_kind_loaded,
    dispatch_file_bytes_loaded_shaded_with_companions, read_opened_file_bytes_with_limit,
};
use occluview_formats::{FormatError, FormatKind, MeshShading};

use crate::ThumbnailError;
use crate::fast_thumb::try_read_fast_thumbnail_mesh_for_kind;
use crate::fidelity::THUMBNAIL_FULL_FIDELITY_FILE_BYTES;
use crate::thumbnail_format::infer_thumbnail_format;

use super::limits::{file_too_large_error, input_too_large_error};
use super::{MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES, cache};

const THUMBNAIL_SHADING: MeshShading = MeshShading::AsWritten;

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

/// Bytes are already under the input cap; `kind` overrides inference.
pub(super) fn load_thumbnail_mesh_from_bytes_kind(
    kind: FormatKind,
    bytes: &[u8],
) -> Result<Mesh, ThumbnailError> {
    select_thumbnail_mesh(
        bytes.len() as u64 <= THUMBNAIL_FULL_FIDELITY_FILE_BYTES,
        || dispatch_by_kind_loaded(kind, bytes, THUMBNAIL_SHADING).map_err(ThumbnailError::from),
        || try_read_fast_thumbnail_mesh_for_kind(kind, bytes),
        |kind| non_renderable_thumbnail_error(kind).into(),
    )
}

pub(super) fn load_thumbnail_mesh_from_file(
    path: &Path,
    metadata: cache::ThumbnailFileMetadata,
) -> Result<Mesh, ThumbnailError> {
    if metadata.byte_len > MAX_THUMBNAIL_FILE_BYTES as u64 {
        return Err(file_too_large_error(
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
        return Err(file_too_large_error(bytes.len()));
    }
    select_thumbnail_mesh(
        bytes.len() as u64 <= THUMBNAIL_FULL_FIDELITY_FILE_BYTES,
        || {
            dispatch_file_bytes_loaded_shaded_with_companions(path, file_bytes, THUMBNAIL_SHADING)
                .map_err(ThumbnailError::from)
        },
        || try_read_fast_thumbnail_mesh_for_kind(kind, bytes),
        |kind| non_renderable_thumbnail_error(kind).into(),
    )
}

pub(super) fn thumbnail_format_kind_from_file_bytes(
    file_bytes: &FileBytes,
) -> Result<FormatKind, ThumbnailError> {
    infer_thumbnail_format(Some(file_bytes.extension()), file_bytes.as_slice()).map_err(Into::into)
}

/// Pick the full-fidelity mesh or the fast surrogate for a thumbnail or preview load.
///
/// With `prefer_full`, `full` runs first and `fast` answers only when `full` fails or returns a
/// non-renderable mesh; otherwise `fast` runs first and `full` is the fallback. A mesh counts
/// only when [`thumbnail_mesh_is_renderable`]. When neither reader yields a renderable mesh,
/// returns the preferred reader's error, or `non_renderable(kind)` when it returned a mesh.
///
/// # Errors
/// Returns the preferred reader's error when neither reader yields a renderable mesh, or
/// `non_renderable(kind)` when the preferred reader returned a non-renderable mesh.
pub fn select_thumbnail_mesh<E>(
    prefer_full: bool,
    full: impl FnOnce() -> Result<LoadedMesh, E>,
    fast: impl FnOnce() -> Option<Mesh>,
    non_renderable: impl FnOnce(FormatKind) -> E,
) -> Result<Mesh, E> {
    if prefer_full {
        match full() {
            Ok(loaded) if thumbnail_mesh_is_renderable(&loaded.mesh) => return Ok(loaded.mesh),
            full_result => {
                if let Some(mesh) = fast()
                    && thumbnail_mesh_is_renderable(&mesh)
                {
                    return Ok(mesh);
                }
                return match full_result {
                    Err(error) => Err(error),
                    Ok(loaded) => Err(non_renderable(loaded.kind)),
                };
            }
        }
    }

    if let Some(mesh) = fast()
        && thumbnail_mesh_is_renderable(&mesh)
    {
        return Ok(mesh);
    }
    let loaded = full()?;
    if thumbnail_mesh_is_renderable(&loaded.mesh) {
        Ok(loaded.mesh)
    } else {
        Err(non_renderable(loaded.kind))
    }
}

/// Whether `mesh` has finite extent and at least one drawable point or triangle.
#[must_use]
pub fn thumbnail_mesh_is_renderable(mesh: &Mesh) -> bool {
    if mesh.vertices().is_empty() {
        return false;
    }
    let bbox = mesh.bbox();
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
        reason: "no renderable geometry (empty, degenerate or non-finite)".to_string(),
    }
}
