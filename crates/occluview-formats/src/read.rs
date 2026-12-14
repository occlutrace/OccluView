//! File input, memory admission, and scene assembly for format readers.

mod batch;
mod bytes;

pub use batch::{read_files, read_files_with_memory_budget};
pub use bytes::{
    FileBytes, OpenedFileBytes, read_file_bytes, read_file_bytes_with_limit,
    read_opened_file_bytes_with_limit,
};
#[cfg(test)]
pub(crate) use batch::import_batches;

use std::path::Path;

use occluview_core::Mesh;

use crate::dispatch::LoadedMesh;
use crate::error::FormatError;

/// Default file-size limit for the path-based readers, in bytes (1 GiB).
pub const MAX_IMPORT_BYTES: u64 = 1 << 30;

/// Byte budget used to group one import batch; a batch always takes its first file.
pub const IMPORT_BATCH_BUDGET_BYTES: u64 = 512 << 20;

/// Maximum files in one import batch, parsed in parallel.
pub const IMPORT_PARALLELISM: usize = 2;

/// Read one file into a mesh using reconstructed shading.
///
/// A companion image beside the file is attached when the mesh has texture
/// coordinates. A missing image is not an error.
///
/// # Errors
///
/// Returns [`FormatError`] when the format is unsupported or deferred, the file
/// exceeds [`MAX_IMPORT_BYTES`], the memory estimate exceeds the import budget,
/// the file cannot be read, or the reader rejects its bytes.
pub fn read_file(path: &Path) -> Result<Mesh, FormatError> {
    read_file_loaded(path).map(|loaded| loaded.mesh)
}

/// Read one file into geometry plus its format and unit interpretation, using reconstructed shading.
///
/// # Errors
///
/// Returns [`FormatError`] when the format is unsupported or deferred, the file
/// exceeds [`MAX_IMPORT_BYTES`], the memory estimate exceeds the import budget,
/// the file cannot be read, or the reader rejects its bytes.
pub fn read_file_loaded(path: &Path) -> Result<LoadedMesh, FormatError> {
    read_file_loaded_shaded(path, crate::MeshShading::Reconstructed)
}

/// Read one file into a mesh, applying the chosen shading where supported.
///
/// # Errors
///
/// Returns [`FormatError`] when the format is unsupported or deferred, the file
/// exceeds [`MAX_IMPORT_BYTES`], the memory estimate exceeds the import budget,
/// the file cannot be read, or the reader rejects its bytes.
pub fn read_file_shaded(path: &Path, shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    read_file_loaded_shaded(path, shading).map(|loaded| loaded.mesh)
}

/// Read one file into geometry plus its format and unit interpretation, applying the chosen shading where supported.
///
/// # Errors
///
/// Returns [`FormatError`] when the format is unsupported or deferred, the file
/// exceeds [`MAX_IMPORT_BYTES`], the memory estimate exceeds the import budget,
/// the file cannot be read, or the reader rejects its bytes.
pub fn read_file_loaded_shaded(
    path: &Path,
    shading: crate::MeshShading,
) -> Result<LoadedMesh, FormatError> {
    read_file_loaded_shaded_with_limit(path, shading, MAX_IMPORT_BYTES)
}

/// As [`read_file_loaded_shaded`], with `limit` bounding the primary file read.
///
/// # Errors
///
/// Returns [`FormatError`] when the format is unsupported or deferred, the file
/// exceeds `limit`, the memory estimate exceeds the import budget, the file
/// cannot be read, or the reader rejects its bytes.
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
