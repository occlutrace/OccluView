//! Atomic file export with sibling temporary staging and overwrite handling.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use occluview_core::Mesh;

use crate::error::FormatError;

use super::publish::{
    create_export_temp, publish_new_export_file, replace_export_file, resolve_overwrite_destination,
};
use super::{
    MeshWriteFormat, MeshWriteOptions, MeshWriteReport, ensure_format_can_represent,
    write_mesh_unchecked,
};

/// Write a mesh to a newly created file; an existing path is an error. The export is staged in a
/// sibling temporary and published only when complete.
///
/// # Errors
/// Returns [`FormatError`] when the format cannot represent the mesh or the file cannot be
/// created, written, or published; an existing `path` reports [`FormatError::Io`] with
/// [`std::io::ErrorKind::AlreadyExists`].
pub fn write_mesh_to_new_file(
    path: &Path,
    mesh: &Mesh,
    format: MeshWriteFormat,
    options: MeshWriteOptions,
) -> Result<MeshWriteReport, FormatError> {
    write_via_temp(path, mesh, format, options, true)
}

/// Write a mesh over the file at `path`, creating it when absent; a symlink chain of up to eight
/// links is followed. The export is staged in a sibling temporary and replaces the destination
/// only when complete; on Unix an existing destination keeps its file mode.
///
/// # Errors
/// Returns [`FormatError`] when the format cannot represent the mesh, the symlink chain does not
/// resolve, or the destination cannot be written or replaced.
pub fn write_mesh_overwrite(
    path: &Path,
    mesh: &Mesh,
    format: MeshWriteFormat,
    options: MeshWriteOptions,
) -> Result<MeshWriteReport, FormatError> {
    write_via_temp(path, mesh, format, options, false)
}

fn write_via_temp(
    path: &Path,
    mesh: &Mesh,
    format: MeshWriteFormat,
    options: MeshWriteOptions,
    create_new: bool,
) -> Result<MeshWriteReport, FormatError> {
    ensure_format_can_represent(mesh, format, &options)?;
    let destination = if create_new {
        path.to_path_buf()
    } else {
        resolve_overwrite_destination(path)?
    };
    #[cfg(unix)]
    let destination_permissions = if create_new {
        None
    } else {
        match std::fs::metadata(&destination) {
            Ok(metadata) => Some(metadata.permissions()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        }
    };
    #[cfg(not(unix))]
    let destination_permissions: Option<std::fs::Permissions> = None;
    let (temporary, file) = create_export_temp(&destination, destination_permissions)?;
    let report = match write_mesh_to_sink(file, mesh, format, options) {
        Ok(report) => report,
        Err(error) => {
            // Best-effort cleanup of the temporary file after the write failure.
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
    };
    let published = if create_new {
        publish_new_export_file(&temporary, path)
    } else {
        replace_export_file(&temporary, &destination)
    };
    if let Err(error) = published {
        // Best-effort cleanup of the temporary file after the publish failure.
        let _ = std::fs::remove_file(&temporary);
        return Err(error.into());
    }
    Ok(report)
}

fn write_mesh_to_sink(
    file: File,
    mesh: &Mesh,
    format: MeshWriteFormat,
    options: MeshWriteOptions,
) -> Result<MeshWriteReport, FormatError> {
    let mut writer = BufWriter::new(file);
    let report = write_mesh_unchecked(&mut writer, mesh, format, options)?;
    writer.flush()?;
    writer
        .into_inner()
        .map_err(std::io::IntoInnerError::into_error)?
        .sync_all()?;
    Ok(report)
}

#[cfg(test)]
mod tests;
