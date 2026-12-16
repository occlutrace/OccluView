//! Whole-scene export with each visible layer's pose baked into its geometry.

use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

use occluview_core::{Mesh, MeshKind, Scene, SceneMesh, SceneMeshId, Vertex};
use occluview_formats::FormatError;
use occluview_formats::write::{
    MeshWriteFormat, MeshWriteOptions, MeshWriteReport, write_mesh_overwrite,
    write_mesh_to_new_file,
};

use crate::app::SceneContext;
use crate::app::layer_export::{
    append_mesh_export_warnings, automatic_export_format, default_layer_export_directory,
    default_layer_export_stem, format_for_mesh_payload, layer_export_file_dialog,
    mesh_export_format_from_path, mesh_export_warning_summary, mesh_write_extension,
    normalize_layer_export_path, posed_mesh, representable_export_format,
    unique_layer_export_paths,
};
use crate::app::state_ui::{AppErrorAction, AppErrorDialog};
use crate::i18n::{LocaleManager, MessageId, message_id};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneMergeError {
    MixedGeometryKinds,
    VertexCountOverflow,
    InvalidGeometry,
}

impl SceneMergeError {
    fn message_key(self) -> MessageId {
        match self {
            Self::MixedGeometryKinds => message_id!("export-scene-error-mixed"),
            Self::VertexCountOverflow => message_id!("export-scene-error-too-many-vertices"),
            Self::InvalidGeometry => message_id!("export-scene-error-invalid"),
        }
    }
}

fn merge_drops_visible_texture(scene: &Scene) -> bool {
    scene.meshes().iter().filter(|entry| entry.visible).count() > 1
        && scene
            .meshes()
            .iter()
            .any(|entry| entry.visible && entry.mesh.texture().is_some())
}

impl SceneContext<'_> {
    /// Write every visible layer as one posed file; a merge drops textures.
    pub(in crate::app) fn save_scene_dialog(&mut self) {
        let ctx = self.ui.repaint_ctx.clone();
        if self.refuse_export_during_stroke(&ctx) {
            return;
        }
        self.finish_align_drag();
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
                self.report_scene_merge_error(error);
                return;
            }
        };
        let dropped_texture = merge_drops_visible_texture(scene.as_ref());

        let Some((path, format)) = self.choose_scene_export_target(&mesh) else {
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
                self.finish_scene_export_success(&path, &report, &written, dropped_texture);
            }
            Err(error) => {
                let detail = error.to_string();
                let details = format!(
                    "{}\n\n{}\n{}\n\n{}\n{error:#}",
                    self.ui
                        .locale
                        .tr(message_id!("export-scene-failed-details-heading")),
                    self.ui.locale.tr(message_id!("detail-path-label")),
                    path.display(),
                    self.ui.locale.tr(message_id!("detail-error-label")),
                );
                self.report_scene_export_failure(&detail, details);
            }
        }
    }

    fn report_scene_merge_error(&mut self, error: SceneMergeError) {
        let detail = self.ui.locale.tr(error.message_key());
        let details = format!(
            "{}\n\n{}\n{detail}",
            self.ui
                .locale
                .tr(message_id!("export-scene-failed-details-heading")),
            self.ui.locale.tr(message_id!("detail-error-label")),
        );
        self.report_scene_export_failure(&detail, details);
    }

    fn choose_scene_export_target(&mut self, mesh: &Mesh) -> Option<(PathBuf, MeshWriteFormat)> {
        let default_format = format_for_mesh_payload(mesh);
        let extension = mesh_write_extension(default_format);
        let scene_name = self.ui.locale.tr(message_id!("workspace-scene-fallback"));
        let mut dialog = layer_export_file_dialog(default_format, &self.ui.locale)
            .set_file_name(format!("{scene_name}.{extension}"));
        if let Some(directory) = default_layer_export_directory(
            &self.document.current_paths,
            0,
            self.persistence.last_export_dir.as_deref(),
        ) {
            dialog = dialog.set_directory(directory);
        }
        let selected = dialog.save_file()?;
        let path = normalize_layer_export_path(selected, default_format);
        let Ok(format) = mesh_export_format_from_path(&path, &self.ui.locale) else {
            self.scene_ui.status_message =
                Some(self.ui.locale.tr(message_id!("export-unsupported-format")));
            return None;
        };
        Some((path, format))
    }

    fn finish_scene_export_success(
        &mut self,
        path: &Path,
        report: &MeshWriteReport,
        written: &[SceneMeshId],
        dropped_texture: bool,
    ) {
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
        self.document.forget_unsaved_edits(written);
        self.remember_export_directory(path);
        self.scene_ui.status_message = Some(append_mesh_export_warnings(
            saved,
            warnings.as_deref(),
            &self.ui.locale,
        ));
    }

    fn report_scene_export_failure(&mut self, detail: &str, details: String) {
        let summary = self.ui.locale.tr_with(
            message_id!("export-scene-failed-summary"),
            &[("detail", detail)],
        );
        self.scene_ui.status_message = Some(summary.clone());
        self.ui.app_error = Some(AppErrorDialog {
            title: self.ui.locale.tr(message_id!("export-scene-failed-title")),
            summary,
            details,
            action: AppErrorAction::None,
        });
    }

    /// Write each visible layer to its own file in a chosen folder, in its current pose.
    pub(in crate::app) fn save_each_layer_dialog(&mut self) {
        let ctx = self.ui.repaint_ctx.clone();
        if self.refuse_export_during_stroke(&ctx) {
            return;
        }
        self.finish_align_drag();
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        if !scene.meshes().iter().any(|entry| entry.visible) {
            self.scene_ui.status_message =
                Some(self.ui.locale.tr(message_id!("export-nothing-visible")));
            return;
        }
        let Some(directory) = self.choose_layer_export_directory() else {
            return;
        };

        let paths = self.document.current_paths.clone();
        let visible: Vec<(usize, &SceneMesh)> = scene
            .meshes()
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.visible)
            .collect();
        let (specs, destinations, mut renamed) =
            layer_export_specs(scene.as_ref(), &visible, &paths, &directory);

        let mut written = 0usize;
        let mut successful_layers = Vec::with_capacity(visible.len());
        let mut failures = Vec::new();
        let mut warning_messages = Vec::new();
        for ((_, entry), (path, (stem, format))) in
            visible.iter().zip(destinations.iter().zip(&specs))
        {
            match write_layer_export_new_with_retry(LayerExportRetry {
                initial_path: path,
                directory: &directory,
                stem,
                format: *format,
                entry,
                locale: &self.ui.locale,
            }) {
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

        self.remember_batch_export(&directory, written, &successful_layers);
        let dir_text = directory.display().to_string();
        let warning_text = (!warning_messages.is_empty()).then(|| warning_messages.join("; "));
        self.scene_ui.status_message = Some(append_mesh_export_warnings(
            layer_export_status(&self.ui.locale, &dir_text, written, failed, renamed),
            warning_text.as_deref(),
            &self.ui.locale,
        ));
        if !failures.is_empty() {
            self.ui.app_error = Some(layer_export_failure_dialog(
                &self.ui.locale,
                failed,
                &failures,
            ));
        }
    }

    fn choose_layer_export_directory(&mut self) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new();
        if let Some(start) = default_layer_export_directory(
            &self.document.current_paths,
            0,
            self.persistence.last_export_dir.as_deref(),
        ) {
            dialog = dialog.set_directory(start);
        }
        dialog.pick_folder()
    }

    fn remember_batch_export(
        &mut self,
        directory: &Path,
        written: usize,
        successful_layers: &[SceneMeshId],
    ) {
        if written > 0 {
            self.remember_export_folder(directory);
        }
        if !successful_layers.is_empty() {
            // Failed layers stay dirty; successful ones need no second export.
            self.document.forget_unsaved_edits(successful_layers);
        }
    }
}

fn layer_export_specs(
    scene: &Scene,
    visible: &[(usize, &SceneMesh)],
    paths: &[PathBuf],
    directory: &Path,
) -> (Vec<(String, MeshWriteFormat)>, Vec<PathBuf>, usize) {
    let specs: Vec<(String, MeshWriteFormat)> = visible
        .iter()
        .map(|(index, entry)| {
            // A point cloud is clamped off STL so every name stays writable.
            let format = representable_export_format(
                automatic_export_format(paths, *index, &entry.mesh),
                &entry.mesh,
            );
            (
                default_layer_export_stem(paths, scene, *index, format),
                format,
            )
        })
        .collect();
    let destinations = unique_layer_export_paths(directory, &specs);
    // A stem that differs from the layer's own was renamed to stay unique.
    let renamed = destinations
        .iter()
        .zip(&specs)
        .filter(|(path, (stem, _))| {
            path.file_stem()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name != stem)
        })
        .count();
    (specs, destinations, renamed)
}

fn layer_export_status(
    locale: &LocaleManager,
    dir_text: &str,
    written: usize,
    failed: usize,
    renamed: usize,
) -> String {
    match (failed == 0, renamed == 0) {
        (true, true) => locale.tr_plural(
            message_id!("export-layers-saved"),
            &[("dir", dir_text)],
            &[("written", written)],
        ),
        (false, true) => locale.tr_plural(
            message_id!("export-layers-saved-failed"),
            &[("dir", dir_text)],
            &[("written", written), ("failed", failed)],
        ),
        (true, false) => locale.tr_plural(
            message_id!("export-layers-saved-renamed"),
            &[("dir", dir_text)],
            &[("written", written), ("renamed", renamed)],
        ),
        (false, false) => locale.tr_plural(
            message_id!("export-layers-saved-failed-renamed"),
            &[("dir", dir_text)],
            &[
                ("written", written),
                ("failed", failed),
                ("renamed", renamed),
            ],
        ),
    }
}

fn layer_export_failure_dialog(
    locale: &LocaleManager,
    failed: usize,
    failures: &[String],
) -> AppErrorDialog {
    AppErrorDialog {
        title: locale.tr(message_id!("mesh-export-failed-title")),
        summary: locale.tr_plural(
            message_id!("export-layers-failed-summary"),
            &[],
            &[("failed", failed)],
        ),
        details: format!(
            "{}\n\n{}",
            locale.tr(message_id!("export-layers-failed-details-heading")),
            failures.join("\n"),
        ),
        action: AppErrorAction::None,
    }
}

/// Write one batch layer without replacing an existing file; a collision advances the name.
struct LayerExportRetry<'a> {
    initial_path: &'a Path,
    directory: &'a Path,
    stem: &'a str,
    format: MeshWriteFormat,
    entry: &'a SceneMesh,
    locale: &'a LocaleManager,
}

fn write_layer_export_new_with_retry(
    retry: LayerExportRetry<'_>,
) -> Result<(PathBuf, MeshWriteReport), FormatError> {
    let LayerExportRetry {
        initial_path,
        directory,
        stem,
        format,
        entry,
        locale,
    } = retry;
    let posed = posed_mesh(entry);
    let extension = mesh_write_extension(format);
    let mut candidate = initial_path.to_path_buf();
    let mut ordinal = initial_collision_ordinal(initial_path, stem, extension);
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
    Err(FormatError::Io(Error::new(
        ErrorKind::AlreadyExists,
        locale.tr(message_id!("export-too-many-collisions")),
    )))
}

/// Next suffix ordinal after the one already carried by `initial_path`, if any.
fn initial_collision_ordinal(initial_path: &Path, stem: &str, extension: &str) -> usize {
    let Some(file_name) = initial_path.file_name().and_then(|name| name.to_str()) else {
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

fn export_path_already_exists(error: &FormatError) -> bool {
    matches!(
        error,
        FormatError::Io(error)
            if error.kind() == ErrorKind::AlreadyExists
    )
}

/// Every visible layer merged into one posed mesh; a single visible layer is kept unmerged.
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
