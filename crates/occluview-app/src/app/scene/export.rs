//! Whole-scene export with each visible layer's pose baked into its geometry.

use std::fmt;
use std::path::{Path, PathBuf};

use occluview_core::{Mesh, MeshKind, Scene, SceneMesh, SceneMeshId, Vertex};
use occluview_formats::write::{
    write_mesh_overwrite, write_mesh_to_new_file, MeshWriteFormat, MeshWriteOptions,
    MeshWriteReport,
};

use super::super::mesh_edit::export::{
    append_mesh_export_warnings, automatic_export_format, default_layer_export_directory,
    default_layer_export_stem, format_for_mesh_payload, layer_export_file_dialog,
    mesh_export_format_from_path, mesh_export_warning_summary, mesh_write_extension,
    normalize_layer_export_path, posed_mesh, representable_export_format, unique_layer_export_paths,
};
use crate::app::state_ui::{AppErrorAction, AppErrorDialog};
use crate::app::SceneContext;
use crate::i18n::message_id;

/// PLY when the payload needs colour, a texture or a mapping, and for any point
/// cloud; STL only for a triangle mesh with nothing to lose.
fn scene_export_format(mesh: &Mesh) -> MeshWriteFormat {
    representable_export_format(format_for_mesh_payload(mesh), mesh)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneMergeError {
    MixedGeometryKinds,
    VertexCountOverflow,
    InvalidGeometry,
}

impl fmt::Display for SceneMergeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MixedGeometryKinds => formatter.write_str(
                "a scene export cannot combine triangle meshes and point clouds; export those layers separately",
            ),
            Self::VertexCountOverflow => {
                formatter.write_str("the merged scene has too many vertices for one mesh")
            }
            Self::InvalidGeometry => {
                formatter.write_str("the merged scene failed mesh validation")
            }
        }
    }
}

impl std::error::Error for SceneMergeError {}

fn merge_drops_visible_texture(scene: &Scene) -> bool {
    scene.meshes().iter().filter(|entry| entry.visible).count() > 1
        && scene
            .meshes()
            .iter()
            .any(|entry| entry.visible && entry.mesh.texture().is_some())
}

impl SceneContext<'_> {
    /// Write every visible layer, in its current pose, as one file. A texture
    /// belongs to one mesh and is dropped from a merge; the status line says so.
    pub(in crate::app) fn save_scene_dialog(&mut self) {
        let ctx = self.ui.repaint_ctx.clone();
        if self.refuse_export_during_stroke(&ctx) {
            return;
        }
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let mesh = match merged_scene_mesh(scene.as_ref()) {
            Ok(Some(mesh)) => mesh,
            Ok(None) => {
                self.scene_ui.status_message =
                    Some(self.ui.locale.tr(message_id!("export-nothing-visible")));
                return;
            }
            Err(error) => {
                let detail = error.to_string();
                let summary = self.ui.locale.tr_with(
                    message_id!("export-scene-failed-summary"),
                    &[("detail", detail.as_str())],
                );
                self.scene_ui.status_message = Some(summary.clone());
                self.ui.app_error = Some(AppErrorDialog {
                    title: self.ui.locale.tr(message_id!("export-scene-failed-title")),
                    summary,
                    details: format!("Scene export failed\n\nError:\n{detail}"),
                    action: AppErrorAction::None,
                });
                return;
            }
        };
        let dropped_texture = merge_drops_visible_texture(scene.as_ref());

        let default_format = scene_export_format(&mesh);
        let extension = mesh_write_extension(default_format);
        let mut dialog =
            layer_export_file_dialog(default_format).set_file_name(format!("scene.{extension}"));
        if let Some(directory) = default_layer_export_directory(
            &self.document.current_paths,
            0,
            self.persistence.last_export_dir.as_deref(),
        ) {
            dialog = dialog.set_directory(directory);
        }
        let Some(selected) = dialog.save_file() else {
            return;
        };
        let path = normalize_layer_export_path(selected, default_format);
        let Ok(format) = mesh_export_format_from_path(&path) else {
            self.scene_ui.status_message =
                Some(self.ui.locale.tr(message_id!("export-unsupported-format")));
            return;
        };

        // Only visible layers are marked saved; hidden layers keep their edits.
        let written: Vec<SceneMeshId> = scene
            .meshes()
            .iter()
            .filter(|entry| entry.visible)
            .map(SceneMesh::id)
            .collect();
        match write_mesh_overwrite(&path, &mesh, format, MeshWriteOptions::default()) {
            Ok(report) => {
                let saved = if dropped_texture {
                    self.ui.locale.tr_with(
                        message_id!("export-scene-saved-unmerged"),
                        &[("path", &path.display().to_string())],
                    )
                } else {
                    self.ui.locale.tr_with(
                        message_id!("export-scene-saved"),
                        &[("path", &path.display().to_string())],
                    )
                };
                let warnings = mesh_export_warning_summary(&report.warnings, &self.ui.locale);
                self.document.forget_unsaved_edits(&written);
                self.remember_export_directory(&path);
                self.scene_ui.status_message = Some(append_mesh_export_warnings(
                    saved,
                    warnings.as_deref(),
                    &self.ui.locale,
                ));
            }
            Err(error) => {
                let summary = self.ui.locale.tr_with(
                    message_id!("export-scene-failed-summary"),
                    &[("detail", &error.to_string())],
                );
                self.scene_ui.status_message = Some(summary.clone());
                self.ui.app_error = Some(AppErrorDialog {
                    title: self.ui.locale.tr(message_id!("export-scene-failed-title")),
                    summary,
                    details: format!(
                        "Scene export failed\n\nPath:\n{}\n\nError:\n{error:#}",
                        path.display()
                    ),
                    action: AppErrorAction::None,
                });
            }
        }
    }

    /// Write every visible layer to its own file in a chosen folder, each in its
    /// current pose. Partial success and warnings are reported in one batch.
    #[expect(clippy::too_many_lines)]
    pub(in crate::app) fn save_each_layer_dialog(&mut self) {
        let ctx = self.ui.repaint_ctx.clone();
        if self.refuse_export_during_stroke(&ctx) {
            return;
        }
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        if !scene.meshes().iter().any(|entry| entry.visible) {
            self.scene_ui.status_message =
                Some(self.ui.locale.tr(message_id!("export-nothing-visible")));
            return;
        }
        let mut dialog = rfd::FileDialog::new();
        if let Some(start) = default_layer_export_directory(
            &self.document.current_paths,
            0,
            self.persistence.last_export_dir.as_deref(),
        ) {
            dialog = dialog.set_directory(start);
        }
        let Some(directory) = dialog.pick_folder() else {
            return;
        };

        let paths = self.document.current_paths.clone();
        let visible: Vec<(usize, &SceneMesh)> = scene
            .meshes()
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.visible)
            .collect();
        let specs: Vec<(String, MeshWriteFormat)> = visible
            .iter()
            .map(|(index, entry)| {
                // A point cloud is clamped off STL so every name stays writable.
                let format = representable_export_format(
                    automatic_export_format(&paths, *index, &entry.mesh),
                    &entry.mesh,
                );
                (
                    default_layer_export_stem(&paths, scene.as_ref(), *index, format),
                    format,
                )
            })
            .collect();
        let destinations = unique_layer_export_paths(&directory, &specs);
        // A stem that differs from the layer's own was renamed around an existing file.
        let mut renamed = destinations
            .iter()
            .zip(&specs)
            .filter(|(path, (stem, _))| {
                path.file_stem()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name != stem)
            })
            .count();

        let mut written = 0usize;
        let mut successful_layers = Vec::with_capacity(visible.len());
        let mut failures = Vec::new();
        let mut warning_messages = Vec::new();
        for ((_, entry), (path, (stem, format))) in
            visible.iter().zip(destinations.iter().zip(&specs))
        {
            match write_layer_export_new_with_retry(path, &directory, stem, *format, entry) {
                Ok((actual_path, report)) => {
                    written += 1;
                    if actual_path != *path {
                        renamed += 1;
                    }
                    if let Some(warnings) =
                        mesh_export_warning_summary(&report.warnings, &self.ui.locale)
                    {
                        warning_messages.push(format!("{}: {warnings}", actual_path.display()));
                    }
                    successful_layers.push(entry.id());
                }
                Err(error) => failures.push(format!("{}: {error:#}", path.display())),
            }
        }
        let failed = failures.len();

        if written > 0 {
            self.remember_export_folder(&directory);
        }
        if !successful_layers.is_empty() {
            // Failed layers stay dirty; successful ones need no second export.
            self.document.forget_unsaved_edits(&successful_layers);
        }
        let dir_text = directory.display().to_string();
        let status = match (failed == 0, renamed == 0) {
            (true, true) => self.ui.locale.tr_plural(
                message_id!("export-layers-saved"),
                &[("dir", &dir_text)],
                &[("written", written)],
            ),
            (false, true) => self.ui.locale.tr_plural(
                message_id!("export-layers-saved-failed"),
                &[("dir", &dir_text)],
                &[("written", written), ("failed", failed)],
            ),
            (true, false) => self.ui.locale.tr_plural(
                message_id!("export-layers-saved-renamed"),
                &[("dir", &dir_text)],
                &[("written", written), ("renamed", renamed)],
            ),
            (false, false) => self.ui.locale.tr_plural(
                message_id!("export-layers-saved-failed-renamed"),
                &[("dir", &dir_text)],
                &[
                    ("written", written),
                    ("failed", failed),
                    ("renamed", renamed),
                ],
            ),
        };
        let warning_text = (!warning_messages.is_empty()).then(|| warning_messages.join("; "));
        self.scene_ui.status_message = Some(append_mesh_export_warnings(
            status,
            warning_text.as_deref(),
            &self.ui.locale,
        ));
        if !failures.is_empty() {
            self.ui.app_error = Some(AppErrorDialog {
                title: self.ui.locale.tr(message_id!("mesh-export-failed-title")),
                summary: self.ui.locale.tr_with(
                    message_id!("mesh-export-failed-summary"),
                    &[("detail", &format!("{failed} layer export(s) failed"))],
                ),
                details: format!("Batch layer export failed\n\n{}", failures.join("\n")),
                action: AppErrorAction::None,
            });
        }
    }
}

/// Write one batch layer without replacing an existing file. A collision advances
/// to the next numbered name; after 1024 attempts the export fails with
/// `FormatError::Io(AlreadyExists)`.
fn write_layer_export_new_with_retry(
    initial_path: &Path,
    directory: &Path,
    stem: &str,
    format: MeshWriteFormat,
    entry: &SceneMesh,
) -> Result<(PathBuf, MeshWriteReport), occluview_formats::FormatError> {
    let posed = posed_mesh(entry);
    let extension = mesh_write_extension(format);
    let mut candidate = initial_path.to_path_buf();
    let mut ordinal = 2_usize;
    for _ in 0..1024 {
        match write_mesh_to_new_file(&candidate, &posed, format, MeshWriteOptions::default()) {
            Ok(report) => return Ok((candidate, report)),
            Err(error) if export_path_already_exists(&error) => {
                candidate = directory.join(format!("{stem} ({ordinal}).{extension}"));
                ordinal = ordinal.saturating_add(1);
            }
            Err(error) => return Err(error),
        }
    }
    Err(occluview_formats::FormatError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "too many concurrent export name collisions",
    )))
}

fn export_path_already_exists(error: &occluview_formats::FormatError) -> bool {
    matches!(
        error,
        occluview_formats::FormatError::Io(error)
            if error.kind() == std::io::ErrorKind::AlreadyExists
    )
}

/// Every visible layer merged into one posed mesh, or `None` when nothing visible
/// remains. A merge drops textures; a single visible layer is exported as itself.
fn merged_scene_mesh(scene: &Scene) -> Result<Option<Mesh>, SceneMergeError> {
    let visible: Vec<&SceneMesh> = scene
        .meshes()
        .iter()
        .filter(|entry| entry.visible)
        .collect();
    let [only] = visible.as_slice() else {
        return merged_layers(&visible);
    };
    if only.mesh.vertices().is_empty() {
        return Ok(None);
    }
    Ok(Some(posed_mesh(only)))
}

fn merged_layers(visible: &[&SceneMesh]) -> Result<Option<Mesh>, SceneMergeError> {
    if visible.is_empty() {
        return Ok(None);
    }
    let has_triangle_mesh = visible
        .iter()
        .any(|entry| entry.mesh.kind() == MeshKind::TriangleMesh);
    let has_point_cloud = visible
        .iter()
        .any(|entry| entry.mesh.kind() == MeshKind::PointCloud);
    if has_triangle_mesh && has_point_cloud {
        return Err(SceneMergeError::MixedGeometryKinds);
    }

    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for entry in visible {
        let posed = posed_mesh(entry);
        let offset =
            u32::try_from(vertices.len()).map_err(|_| SceneMergeError::VertexCountOverflow)?;
        for index in posed.indices() {
            indices.push(
                index
                    .checked_add(offset)
                    .ok_or(SceneMergeError::VertexCountOverflow)?,
            );
        }
        vertices.extend_from_slice(posed.vertices());
    }
    if vertices.is_empty() {
        return Ok(None);
    }
    let name = Some("scene".to_owned());
    if has_point_cloud {
        return Ok(Some(Mesh::point_cloud(name, vertices)));
    }
    Mesh::new(name, vertices, indices)
        .map(Some)
        .map_err(|_| SceneMergeError::InvalidGeometry)
}

#[cfg(test)]
mod tests;
