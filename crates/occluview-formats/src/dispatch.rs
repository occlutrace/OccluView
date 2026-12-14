//! Dispatch a byte buffer to its format reader, by probe or by [`FormatKind`], and
//! re-export the path-based file readers; [`LoadedMesh`] keeps the probed kind and
//! the unit policy with the mesh.

use std::path::Path;

use occluview_core::Mesh;

use crate::error::FormatError;
use crate::memory::{check_estimate, estimate_file_peak_bytes};
use crate::probe::FormatKind;
pub use crate::read::{
    FileBytes, IMPORT_BATCH_BUDGET_BYTES, IMPORT_PARALLELISM, MAX_IMPORT_BYTES, OpenedFileBytes,
    read_file, read_file_bytes, read_file_bytes_with_limit, read_file_loaded,
    read_file_loaded_shaded, read_file_loaded_shaded_with_limit, read_file_shaded, read_files,
    read_files_with_memory_budget, read_opened_file_bytes_with_limit,
};
use crate::units::{UnitInterpretation, policy_for};

/// Read `bytes` as `kind` with reconstructed shading.
///
/// # Errors
/// Returns an error when the reader rejects the bytes or the estimated peak memory
/// exceeds the budget.
pub fn dispatch_by_kind(kind: FormatKind, bytes: &[u8]) -> Result<Mesh, FormatError> {
    dispatch_by_kind_shaded(kind, bytes, crate::MeshShading::Reconstructed)
}

/// A decoded mesh with the detected format kind and unit policy.
#[derive(Clone, Debug)]
pub struct LoadedMesh {
    /// Mesh geometry including any attached texture.
    pub mesh: Mesh,
    /// Format detected from the extension and bytes.
    pub kind: FormatKind,
    /// Unit interpretation reported for the file; the coordinates are not scaled.
    pub units: UnitInterpretation,
}

/// Dispatch bytes the caller already owns; `path` only locates companion images.
///
/// # Errors
/// Returns an error when dispatch fails or the companion OBJ material uses a
/// property this reader cannot preserve.
pub fn dispatch_file_bytes_loaded_shaded_with_companions(
    path: &Path,
    bytes: &FileBytes,
    shading: crate::MeshShading,
) -> Result<LoadedMesh, FormatError> {
    let mut atlas = None;
    let mut loaded = dispatch_by_extension_loaded_with_companion_budget(
        bytes.extension(),
        bytes.as_slice(),
        shading,
        &mut |kind| {
            atlas = crate::companions::find(
                path,
                crate::companions::LocateKind::for_kind(kind),
                bytes.as_slice(),
            )?;
            Ok(atlas.is_some())
        },
    )?;
    crate::companions::attach(&mut loaded.mesh, atlas);
    Ok(loaded)
}

/// Read `bytes` as `kind`. STL, PLY and OBJ apply `shading`; Gltf and Off always reconstruct.
///
/// # Errors
/// Returns an error when the reader rejects the bytes or the estimated peak memory
/// exceeds the budget.
pub fn dispatch_by_kind_shaded(
    kind: FormatKind,
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    dispatch_by_kind_loaded(kind, bytes, shading).map(|loaded| loaded.mesh)
}

/// Read `bytes` as `kind` and return the mesh with its kind and units.
///
/// # Errors
/// Returns an error when the reader rejects the bytes or the estimated peak memory
/// exceeds the budget.
pub fn dispatch_by_kind_loaded(
    kind: FormatKind,
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<LoadedMesh, FormatError> {
    check_estimate(estimate_file_peak_bytes(kind, bytes, 0)?)?;
    dispatch_by_kind_loaded_admitted(kind, bytes, shading, false)
}

/// As [`dispatch_by_kind_loaded`], for bytes whose peak estimate the caller already admitted.
/// `atlas_beside` tells the PLY reader that a companion image exists, so per-corner
/// texture coordinates are kept.
pub(crate) fn dispatch_by_kind_loaded_admitted(
    kind: FormatKind,
    bytes: &[u8],
    shading: crate::MeshShading,
    atlas_beside: bool,
) -> Result<LoadedMesh, FormatError> {
    let mesh = match kind {
        FormatKind::Stl => crate::stl::read_admitted(bytes, shading),
        FormatKind::Ply => crate::ply::read_admitted(bytes, shading, atlas_beside),
        FormatKind::Obj => crate::obj::read_admitted(bytes, shading),
        // The GLB reader only accepts the binary container, so defer JSON only.
        FormatKind::Gltf if looks_like_json(bytes) => Err(FormatError::Deferred {
            format: "glTF",
            reason: ".gltf (JSON) is not read; export .glb".to_string(),
        }),
        FormatKind::Gltf => crate::gltf::read_admitted(bytes),
        FormatKind::Off => crate::off::read_admitted(bytes),
        // Name the format here; this text reaches the load-failure dialog.
        FormatKind::Threemf => Err(FormatError::Deferred {
            format: "3MF",
            reason: "this build has no 3MF reader; export the model as STL, PLY, OBJ, or GLB"
                .to_string(),
        }),
    }?;
    Ok(LoadedMesh {
        mesh,
        kind,
        units: policy_for(kind),
    })
}

/// Read `bytes` using `extension` to pick the reader, with reconstructed shading.
///
/// # Errors
/// Returns an error when probing, the memory estimate, or the reader fails.
pub fn dispatch_by_extension(extension: &str, bytes: &[u8]) -> Result<Mesh, FormatError> {
    dispatch_by_extension_shaded(extension, bytes, crate::MeshShading::Reconstructed)
}

/// Read `bytes` using `extension` to pick the reader and the requested shading.
///
/// # Errors
/// Returns an error when probing, the memory estimate, or the reader fails.
pub fn dispatch_by_extension_shaded(
    extension: &str,
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    dispatch_by_extension_loaded(extension, bytes, shading).map(|loaded| loaded.mesh)
}

/// As [`dispatch_by_extension_shaded`], also reporting the probed kind and units.
///
/// # Errors
/// Returns an error when probing, the memory estimate, or the reader fails.
pub fn dispatch_by_extension_loaded(
    extension: &str,
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<LoadedMesh, FormatError> {
    dispatch_by_extension_loaded_inner(extension, bytes, shading, None)
}

/// Read `bytes` with the companion image admitted to the same budget; `find_atlas` runs once.
fn dispatch_by_extension_loaded_with_companion_budget(
    extension: &str,
    bytes: &[u8],
    shading: crate::MeshShading,
    find_atlas: &mut dyn FnMut(FormatKind) -> Result<bool, FormatError>,
) -> Result<LoadedMesh, FormatError> {
    dispatch_by_extension_loaded_inner(extension, bytes, shading, Some(find_atlas))
}

/// [`dispatch_by_extension_loaded`] with an optional companion lookup that runs before the reader.
fn dispatch_by_extension_loaded_inner(
    extension: &str,
    bytes: &[u8],
    shading: crate::MeshShading,
    find_atlas: Option<&mut dyn FnMut(FormatKind) -> Result<bool, FormatError>>,
) -> Result<LoadedMesh, FormatError> {
    // Pass the bytes unchanged: `probe` accepts a leading BOM and the readers strip it.
    let kind = probe_kind(extension, bytes)?;
    let file_estimate = estimate_file_peak_bytes(kind, bytes, 0)?;
    let companion_estimate = if find_atlas.is_some() {
        crate::memory::estimate_companion_peak_bytes(kind, bytes)
    } else {
        0
    };
    check_estimate(file_estimate.saturating_add(companion_estimate))?;
    let atlas_beside = match find_atlas {
        Some(find) => find(kind)?,
        None => false,
    };
    dispatch_by_kind_loaded_admitted(kind, bytes, shading, atlas_beside)
}

pub(crate) fn probe_kind(extension: &str, bytes: &[u8]) -> Result<FormatKind, FormatError> {
    crate::probe::probe(Some(extension), bytes)
}

/// Whether `bytes` starts a JSON object; a leading BOM is skipped.
fn looks_like_json(bytes: &[u8]) -> bool {
    matches!(
        strip_utf8_bom(bytes)
            .iter()
            .find(|b| !b.is_ascii_whitespace()),
        Some(b'{')
    )
}

fn strip_utf8_bom(bytes: &[u8]) -> &[u8] {
    match bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        Some(rest) => rest,
        None => bytes,
    }
}

#[cfg(test)]
mod tests;
