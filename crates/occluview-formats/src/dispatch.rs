//! Dispatch a file to its format reader by extension.
//!
//! This is the integration seam used by `occluview-app`, `occluview-cli`, and
//! `occluview-shell`. Each concrete reader is wired in here.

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

use occluview_core::Mesh;
use std::path::Path;

/// Parse `bytes` as `kind`, reconstructing normals.
///
/// # Errors
/// [`FormatError`] from admission, parsing, or a recognized-but-unread format.
pub fn dispatch_by_kind(kind: FormatKind, bytes: &[u8]) -> Result<Mesh, FormatError> {
    dispatch_by_kind_shaded(kind, bytes, crate::MeshShading::Reconstructed)
}

/// A parsed mesh, the format that was detected, and the unit policy for it.
#[derive(Clone, Debug)]
pub struct LoadedMesh {
    /// Parsed geometry, in file-native coordinates.
    pub mesh: Mesh,
    /// Format selected by magic probing (falling back to the extension).
    pub kind: FormatKind,
    /// Import-unit policy for that kind (see [`policy_for`]).
    pub units: UnitInterpretation,
}

/// Dispatch bytes the caller already owns.
///
/// `path` is used only to locate companion images; the mesh comes from
/// `bytes`, so a caller's hash and the parsed mesh describe one buffer.
///
/// # Errors
/// Returns [`FormatError`] when dispatch, parsing, companion lookup, or memory
/// admission fails.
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

/// Read `bytes` with an explicit format kind, choosing how vertex normals
/// are produced.
///
/// STL, PLY and OBJ apply `shading`; the Gltf and Off readers always
/// reconstruct.
///
/// # Errors
/// See [`FormatError`].
pub fn dispatch_by_kind_shaded(
    kind: FormatKind,
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    dispatch_by_kind_loaded(kind, bytes, shading).map(|loaded| loaded.mesh)
}

/// As [`dispatch_by_kind_shaded`], additionally reporting the detected kind
/// and its import-unit interpretation.
///
/// # Errors
/// See [`dispatch_by_kind_shaded`].
pub fn dispatch_by_kind_loaded(
    kind: FormatKind,
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<LoadedMesh, FormatError> {
    check_estimate(estimate_file_peak_bytes(kind, bytes, 0)?)?;
    dispatch_by_kind_loaded_admitted(kind, bytes, shading, false)
}

/// `atlas_beside` says the caller found the picture a PLY names beside its
/// file; it changes nothing for the other formats.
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
        // `probe` maps `.gltf` and `.glb` to `Gltf`, but the GLB reader only
        // accepts the binary container. Defer only JSON content, so a corrupt
        // `.glb` still fails as GLB.
        FormatKind::Gltf if looks_like_json(bytes) => Err(FormatError::Deferred {
            format: "glTF",
            reason: ".gltf (JSON) is not read; export .glb".to_string(),
        }),
        FormatKind::Gltf => crate::gltf::read_admitted(bytes),
        FormatKind::Off => crate::off::read_admitted(bytes),
        // No 3MF reader ships in this build. This reason is shown verbatim in
        // the load-failure dialog: name the format and the export that works,
        // never a crate or Rust variant name.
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

/// Read `bytes` by extension and content signature.
///
/// # Errors
/// [`FormatError`] from probing, admission, parsing, or a recognized-but-unread
/// format.
pub fn dispatch_by_extension(extension: &str, bytes: &[u8]) -> Result<Mesh, FormatError> {
    dispatch_by_extension_shaded(extension, bytes, crate::MeshShading::Reconstructed)
}

/// As [`dispatch_by_extension`], choosing how vertex normals
/// are produced.
///
/// # Errors
/// See [`FormatError`].
pub fn dispatch_by_extension_shaded(
    extension: &str,
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    dispatch_by_extension_loaded(extension, bytes, shading).map(|loaded| loaded.mesh)
}

/// As [`dispatch_by_extension_shaded`], additionally reporting the probed
/// kind and its import-unit interpretation. The units follow the probed
/// kind, not the raw extension, so a mislabeled file that magic probing
/// re-routes still gets the policy of the format actually parsed.
///
/// # Errors
/// See [`dispatch_by_extension_shaded`].
pub fn dispatch_by_extension_loaded(
    extension: &str,
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<LoadedMesh, FormatError> {
    dispatch_by_extension_loaded_inner(extension, bytes, shading, None)
}

/// Read a file that has a path, so its companion picture may exist.
///
/// `find_atlas` receives the probed kind and answers whether the picture was
/// found; the memory admitted for the file includes the picture's share.
pub(crate) fn dispatch_by_extension_loaded_with_companion_budget(
    extension: &str,
    bytes: &[u8],
    shading: crate::MeshShading,
    find_atlas: &mut dyn FnMut(FormatKind) -> Result<bool, FormatError>,
) -> Result<LoadedMesh, FormatError> {
    dispatch_by_extension_loaded_inner(extension, bytes, shading, Some(find_atlas))
}

fn dispatch_by_extension_loaded_inner(
    extension: &str,
    bytes: &[u8],
    shading: crate::MeshShading,
    find_atlas: Option<&mut dyn FnMut(FormatKind) -> Result<bool, FormatError>>,
) -> Result<LoadedMesh, FormatError> {
    // Do not strip a BOM here: every text reader strips its own.
    // A binary STL header may begin with those three bytes, and shifting it
    // would move the triangle count.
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
    match crate::probe::probe(Some(extension), bytes) {
        Ok(kind) => Ok(kind),
        Err(FormatError::Unsupported { .. }) => Err(FormatError::Unsupported {
            extension: extension.to_string(),
        }),
        Err(error) => Err(error),
    }
}

/// True when `bytes` starts an object, which is how a `.gltf` (JSON) file
/// begins and how a GLB never does.
///
/// A leading byte-order mark is skipped, as `probe` does before routing.
pub(crate) fn looks_like_json(bytes: &[u8]) -> bool {
    matches!(
        strip_utf8_bom(bytes)
            .iter()
            .find(|b| !b.is_ascii_whitespace()),
        Some(b'{')
    )
}

/// `bytes` without a leading UTF-8 BOM.
fn strip_utf8_bom(bytes: &[u8]) -> &[u8] {
    match bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        Some(rest) => rest,
        None => bytes,
    }
}

#[cfg(test)]
mod tests;
