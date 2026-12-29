//! File input, memory admission, and scene assembly for format readers.

mod batch;
mod bytes;
pub mod gltf;
pub mod obj;
pub mod off;
pub mod ply;
pub mod stl;

pub use batch::{read_files, read_files_with_formats, read_files_with_memory_budget};
pub(crate) use bytes::read_file_bytes_any_extension;
pub use bytes::{
    FileBytes, OpenedFileBytes, read_file_bytes, read_file_bytes_with_limit,
    read_opened_file_bytes_with_limit, read_regular_file,
};

use std::path::Path;

use occluview_core::Mesh;

use crate::dispatch::LoadedMesh;
use crate::error::FormatError;

/// Default file-size limit for the path-based readers, in bytes.
pub const MAX_IMPORT_BYTES: u64 = 1 << 30;

/// Byte budget for grouping one import batch; a batch always takes its first file.
pub const IMPORT_BATCH_BUDGET_BYTES: u64 = 512 << 20;

/// Maximum files in one import batch, parsed in parallel.
pub const IMPORT_PARALLELISM: usize = 2;

/// Read one file into a mesh using reconstructed shading.
///
/// # Errors
/// [`FormatError`] for an unsupported or deferred format, an oversized file or memory estimate,
/// or unreadable or rejected bytes.
pub fn read_file(path: &Path) -> Result<Mesh, FormatError> {
    read_file_loaded(path).map(|loaded| loaded.mesh)
}

/// Read one file into geometry plus its format and unit interpretation, using reconstructed
/// shading.
///
/// # Errors
/// [`FormatError`] for an unsupported or deferred format, an oversized file or memory estimate,
/// or unreadable or rejected bytes.
pub fn read_file_loaded(path: &Path) -> Result<LoadedMesh, FormatError> {
    read_file_loaded_shaded(path, crate::MeshShading::Reconstructed)
}

/// Read one file into a mesh with the chosen shading where supported.
///
/// # Errors
/// [`FormatError`] for an unsupported or deferred format, an oversized file or memory estimate,
/// or unreadable or rejected bytes.
pub fn read_file_shaded(path: &Path, shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    read_file_loaded_shaded(path, shading).map(|loaded| loaded.mesh)
}

/// Read one file into geometry, format and units with the chosen shading where supported.
///
/// # Errors
/// [`FormatError`] for an unsupported or deferred format, an oversized file or memory estimate,
/// or unreadable or rejected bytes.
pub fn read_file_loaded_shaded(
    path: &Path,
    shading: crate::MeshShading,
) -> Result<LoadedMesh, FormatError> {
    read_file_loaded_shaded_with_limit(path, shading, MAX_IMPORT_BYTES)
}

/// As [`read_file_loaded_shaded`], with `limit` bounding the primary file read and a companion
/// image attached when UVs exist.
///
/// # Errors
/// [`FormatError`] for an unsupported or deferred format, a file over `limit` or the memory
/// budget, or unreadable or rejected bytes.
pub fn read_file_loaded_shaded_with_limit(
    path: &Path,
    shading: crate::MeshShading,
    limit: u64,
) -> Result<LoadedMesh, FormatError> {
    let bytes = read_file_bytes_with_limit(path, limit)?;
    crate::dispatch::dispatch_file_bytes_loaded_shaded_with_companions(path, &bytes, shading)
}

#[cfg(test)]
pub(crate) mod tests;
