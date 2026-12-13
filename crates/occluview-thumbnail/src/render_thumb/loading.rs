use super::{
    MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES, ThumbnailError, cache,
    input_too_large_error,
};
use crate::fast_thumb::try_read_fast_thumbnail_mesh_for_kind;
use crate::fidelity::THUMBNAIL_FULL_FIDELITY_FILE_BYTES;
use crate::thumbnail_format::infer_thumbnail_format;
use glam::Vec3;
use occluview_core::Mesh;
use occluview_formats::dispatch::{
    FileBytes, LoadedMesh, OpenedFileBytes, dispatch_by_kind_loaded,
    dispatch_file_bytes_loaded_shaded_with_companions, read_opened_file_bytes_with_limit,
};
use occluview_formats::{FormatError, FormatKind};
use std::path::Path;

/// Thumbnail meshes keep the normals the file wrote.
///
/// Reconstructing normals is most of a read (135 ms of 172 ms for a 326 000
/// triangle arch) and cannot be seen at 256 px: each triangle covers a tenth
/// of a pixel and the two renders differ by a quarter of one step out of 255.
/// The app still reconstructs; only the thumbnail skips it.
const THUMBNAIL_SHADING: occluview_formats::MeshShading = occluview_formats::MeshShading::AsWritten;

// Files at or below THUMBNAIL_FULL_FIDELITY_FILE_BYTES use the canonical
// reader; larger files use the decimating `fast_thumb` reader. The cutoffs
// bound memory, not time: the canonical reader is faster at every size
// measured (grid welding costs more than the parse), and a 186 MB scan holds
// about 420 MB of vertices in a surrogate that hosts several files at once.
// `crate::fidelity` owns the table and why STL differs from the preview.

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

/// Pick the mesh to render, preferring the source appropriate for the file
/// size but never returning unrenderable geometry. A blank result from one
/// source falls back to the other; if neither has geometry, the full reader's
/// error is surfaced, or an empty successful read becomes a corrupt-file
/// error. The public entry point never returns a fully transparent bitmap.
fn select_thumbnail_mesh(
    prefer_full: bool,
    full: impl FnOnce() -> Result<LoadedMesh, FormatError>,
    fast: impl FnOnce() -> Option<Mesh>,
) -> Result<Mesh, ThumbnailError> {
    if prefer_full {
        // Trust the canonical reader; fall back if it fails or returns nothing renderable.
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

    // Above the budget: fast surrogate first, then the full reader.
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

/// True if `mesh` will project to visible pixels: at least one vertex, a
/// finite non-empty bounding box, and (for triangle meshes) one triangle
/// with non-zero area. Point clouds only need spatial extent.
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
    // A 2D bbox is not enough: an all-degenerate soup has a box and rasterizes
    // to nothing. Stop at the first drawable triangle.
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

/// The corrupt-file error for a recognized format with no renderable geometry.
/// Its format name is real, never the `"thumbnail …"` policy sentinel.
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
