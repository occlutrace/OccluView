//! Where an export is written, and the rule for a name that is already taken.

use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

use occluview_core::Mesh;
use occluview_formats::FormatError;
use occluview_formats::write::{
    MeshWriteFormat, MeshWriteOptions, MeshWriteReport, write_mesh_overwrite,
    write_mesh_to_new_file,
};

use super::{mesh_write_extension, normalize_layer_export_path};
use crate::i18n::{LocaleManager, message_id};

/// Suffixes tried before a taken name is reported as an error.
const MAX_NAME_ATTEMPTS: usize = 1024;

/// A save dialog's answer, ready to write.
pub(in crate::app) struct ExportTarget {
    path: PathBuf,
    /// The dialog returned this name whole, so it has already asked about replacing it.
    confirmed: bool,
}

impl ExportTarget {
    /// The dialog asks before replacing only the name it returns, so a name that gets its
    /// extension here never replaces a file.
    pub(in crate::app) fn from_dialog(selected: PathBuf, fallback_format: MeshWriteFormat) -> Self {
        let confirmed = selected.extension().is_some();
        Self {
            path: normalize_layer_export_path(selected, fallback_format),
            confirmed,
        }
    }

    pub(in crate::app) fn path(&self) -> &Path {
        &self.path
    }

    /// Write `mesh` and return the path that holds it.
    pub(in crate::app) fn write(
        &self,
        mesh: &Mesh,
        format: MeshWriteFormat,
        locale: &LocaleManager,
    ) -> Result<(PathBuf, MeshWriteReport), FormatError> {
        if self.confirmed {
            return write_mesh_overwrite(&self.path, mesh, format, MeshWriteOptions::default())
                .map(|report| (self.path.clone(), report));
        }
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        write_to_free_name(
            &FreeName {
                first: &self.path,
                directory: self.path.parent().unwrap_or(Path::new("")),
                stem: &stem,
                format,
            },
            mesh,
            locale,
        )
    }
}

/// A file to create: `first`, then "`stem` (2)", "`stem` (3)" and so on in `directory`.
pub(in crate::app) struct FreeName<'a> {
    pub first: &'a Path,
    pub directory: &'a Path,
    pub stem: &'a str,
    pub format: MeshWriteFormat,
}

/// Write `mesh` without replacing an existing file; a collision advances the name.
pub(in crate::app) fn write_to_free_name(
    name: &FreeName<'_>,
    mesh: &Mesh,
    locale: &LocaleManager,
) -> Result<(PathBuf, MeshWriteReport), FormatError> {
    let extension = mesh_write_extension(name.format);
    let mut candidate = name.first.to_path_buf();
    let mut ordinal = initial_collision_ordinal(name.first, name.stem, extension);
    for _ in 0..MAX_NAME_ATTEMPTS {
        match write_mesh_to_new_file(&candidate, mesh, name.format, MeshWriteOptions::default()) {
            Ok(report) => return Ok((candidate, report)),
            Err(FormatError::Io(error)) if error.kind() == ErrorKind::AlreadyExists => {
                candidate = name
                    .directory
                    .join(format!("{} ({ordinal}).{extension}", name.stem));
                ordinal = ordinal.saturating_add(1);
            }
            Err(error) => return Err(error),
        }
    }
    Err(FormatError::Io(Error::new(
        ErrorKind::AlreadyExists,
        locale.tr(message_id!("export-too-many-collisions")),
    )))
}

/// Next suffix ordinal after the one already carried by `first`, if any.
fn initial_collision_ordinal(first: &Path, stem: &str, extension: &str) -> usize {
    let Some(file_name) = first.file_name().and_then(|name| name.to_str()) else {
        return 2;
    };
    let prefix = format!("{stem} (");
    let suffix = format!(").{extension}");
    let Some(middle) = file_name
        .strip_prefix(&prefix)
        .and_then(|rest| rest.strip_suffix(&suffix))
    else {
        return 2;
    };
    middle
        .parse::<usize>()
        .ok()
        .and_then(|ordinal| ordinal.checked_add(1))
        .unwrap_or(2)
}
