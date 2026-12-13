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

/// Largest single file the viewer reads into memory: 1 GiB, above the shell
/// thumbnail's 512 MiB cap.
pub const MAX_IMPORT_BYTES: u64 = 1 << 30;

/// Bytes in flight while one import batch parses. The first file is always
/// accepted, so one file may exceed this.
pub const IMPORT_BATCH_BUDGET_BYTES: u64 = 512 << 20;

/// Files parsed at once during a multi-file import.
pub const IMPORT_PARALLELISM: usize = 2;

/// Read a file through the canonical format readers.
///
/// # Errors
/// Propagates the read error or the detected format reader's error.
pub fn read_file(path: &Path) -> Result<Mesh, FormatError> {
    read_file_loaded(path).map(|loaded| loaded.mesh)
}

/// As [`read_file`], also reporting the probed kind and units.
///
/// # Errors
/// See [`read_file`].
pub fn read_file_loaded(path: &Path) -> Result<LoadedMesh, FormatError> {
    read_file_loaded_shaded(path, crate::MeshShading::Reconstructed)
}

/// As [`read_file`], choosing how vertex normals are produced.
///
/// # Errors
/// See [`read_file`].
pub fn read_file_shaded(path: &Path, shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    read_file_loaded_shaded(path, shading).map(|loaded| loaded.mesh)
}

/// Read a file with the requested shading, keeping its kind and units.
///
/// # Errors
/// See [`read_file_shaded`].
pub fn read_file_loaded_shaded(
    path: &Path,
    shading: crate::MeshShading,
) -> Result<LoadedMesh, FormatError> {
    read_file_loaded_shaded_with_limit(path, shading, MAX_IMPORT_BYTES)
}

/// Read shaded geometry and companion textures, bounding the primary file read.
/// The limit covers the opened file and the bytes read, including growth after a
/// caller's preflight; companions keep their own limits.
///
/// # Errors
/// See [`read_file_bytes_with_limit`] and [`read_file_shaded`].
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
