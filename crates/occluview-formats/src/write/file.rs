use super::publish::{
    create_export_temp, publish_new_export_file, replace_export_file,
    resolve_overwrite_destination,
};
#[cfg(all(test, not(windows)))]
use super::publish::{should_publish_by_copy, publish_by_exclusive_copy};
use super::{
    ensure_format_can_represent, write_mesh_unchecked, MeshWriteFormat, MeshWriteOptions,
    MeshWriteReport,
};
use crate::error::FormatError;
use occluview_core::Mesh;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// Write a mesh to a newly created file; an existing path is an error.
///
/// # Errors
/// [`FormatError`] if the file cannot be opened or the write fails.
pub fn write_mesh_to_new_file(
    path: &Path,
    mesh: &Mesh,
    format: MeshWriteFormat,
    options: MeshWriteOptions,
) -> Result<MeshWriteReport, FormatError> {
    write_via_temp(path, mesh, format, options, true)
}

/// Write a mesh to a file, truncating any existing content.
/// A symlink is followed, so the target receives the mesh and the link survives.
///
/// # Errors
/// [`FormatError`] if the file cannot be opened or the write fails.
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
    if create_new {
        // Sibling temp: no partial file appears, and an existing destination still collides.
        let (temporary, file) = create_export_temp(path)?;
        let result = write_mesh_to_sink(file, mesh, format, options);
        let report = match result {
            Ok(report) => report,
            Err(error) => {
                let _ = std::fs::remove_file(&temporary);
                return Err(error);
            }
        };
        if let Err(error) = publish_new_export_file(&temporary, path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(error.into());
        }
        return Ok(report);
    }

    // Overwrite writes beside the destination, flushes, then renames. Resolve a
    // symlink first, since rename would replace the link inode, not its target.
    let destination = resolve_overwrite_destination(path)?;
    let (temporary, file) = create_export_temp(&destination)?;
    let result = write_mesh_to_sink(file, mesh, format, options);
    let report = match result {
        Ok(report) => report,
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
    };
    if let Err(error) = replace_export_file(&temporary, &destination) {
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
#[path = "tests.rs"]
mod tests;
