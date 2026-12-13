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

use crate::dispatch::LoadedMesh;
use crate::error::FormatError;
use occluview_core::Mesh;
use std::path::Path;

/// Largest single file the viewer reads into memory, above the shell cap.
pub const MAX_IMPORT_BYTES: u64 = 1 << 30;

/// Bytes in flight while one import batch parses; the first file is always accepted.
pub const IMPORT_BATCH_BUDGET_BYTES: u64 = 512 << 20;

pub const IMPORT_PARALLELISM: usize = 2;

pub fn read_file(path: &Path) -> Result<Mesh, FormatError> {
    read_file_loaded(path).map(|loaded| loaded.mesh)
}

/// Read a file, also reporting the probed kind and units.
pub fn read_file_loaded(path: &Path) -> Result<LoadedMesh, FormatError> {
    read_file_loaded_shaded(path, crate::MeshShading::Reconstructed)
}

/// As [`read_file`], choosing how vertex normals are produced.
pub fn read_file_shaded(path: &Path, shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    read_file_loaded_shaded(path, shading).map(|loaded| loaded.mesh)
}

pub fn read_file_loaded_shaded(
    path: &Path,
    shading: crate::MeshShading,
) -> Result<LoadedMesh, FormatError> {
    read_file_loaded_shaded_with_limit(path, shading, MAX_IMPORT_BYTES)
}

/// Read shaded geometry and companion textures, bounding the primary read. The
/// limit includes growth after a caller's preflight; companions keep their own.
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
