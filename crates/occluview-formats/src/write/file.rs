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
///
/// Returns [`FormatError`] when the format cannot represent the mesh or the file cannot be created,
/// written, or published. An existing `path` reports [`FormatError::Io`] with
/// [`std::io::ErrorKind::AlreadyExists`].
pub fn write_mesh_to_new_file(
    path: &Path,
    mesh: &Mesh,
    format: MeshWriteFormat,
    options: MeshWriteOptions,
) -> Result<MeshWriteReport, FormatError> {
    write_via_temp(path, mesh, format, options, true)
}

/// Write a mesh over the file at `path`, creating it when absent. The export is staged
/// beside the resolved target and moved into place; a symlink is followed to its target.
///
/// # Errors
///
/// Returns [`FormatError`] when the format cannot represent the mesh or the destination cannot be resolved, written, or replaced.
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
