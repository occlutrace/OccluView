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

/// Largest single file the viewer reads into memory.
///
/// The number comes from the test corpus, not a round figure: the largest real
/// scan is a 41 MB intraoral OBJ, and dental packages with embedded textures
/// reach a few hundred MB. A gigabyte is about 25x the largest known scan, far
/// enough that no real scan is refused, close enough that a mistaken pick (a
/// video, a disk image, a multi-gigabyte CBCT export) fails in the reader
/// instead of the allocator. It is above the shell thumbnail's 512 MiB cap, so
/// the viewer never refuses a file the Explorer preview is willing to render.
pub const MAX_IMPORT_BYTES: u64 = 1 << 30;

/// Bytes of file data that may be in flight while one import batch parses.
/// A batch always accepts its first file, so one file may exceed this budget.
pub const IMPORT_BATCH_BUDGET_BYTES: u64 = 512 << 20;

/// Files parsed at once during a multi-file import.
///
/// The cores are shared with the renderer and with whatever else the operator
/// is doing, and parsing is memory-hungry rather than CPU-hungry, so two is the
/// point where a second file is worth it and more are not.
pub const IMPORT_PARALLELISM: usize = 2;

/// Read a file through the canonical format readers.
///
/// # Errors
/// - [`FormatError::Io`], [`FormatError::TooLarge`] or
///   [`FormatError::Unsupported`] from the file read.
/// - The detected format reader's error.
pub fn read_file(path: &Path) -> Result<Mesh, FormatError> {
    read_file_loaded(path).map(|loaded| loaded.mesh)
}

/// As [`read_file`], additionally reporting the probed
/// kind and its import-unit interpretation.
///
/// # Errors
/// See [`read_file`].
pub fn read_file_loaded(path: &Path) -> Result<LoadedMesh, FormatError> {
    read_file_loaded_shaded(path, crate::MeshShading::Reconstructed)
}

/// As [`read_file`], choosing how vertex normals are
/// produced.
///
/// # Errors
/// See [`FormatError`].
pub fn read_file_shaded(path: &Path, shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    read_file_loaded_shaded(path, shading).map(|loaded| loaded.mesh)
}

/// Read a file with the requested shading, retaining its detected kind and units.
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
///
/// The limit applies to the opened file and the bytes actually read, including
/// growth after a caller's preflight. Companion textures retain their separate
/// decoding and memory-admission limits.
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
