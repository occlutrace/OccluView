//! Layer export flow: format selection, save dialogs, export guards, and warnings.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use eframe::egui;
use glam::{Affine3A, DAffine3, DMat3, DVec3};
use occluview_core::{Mesh, MeshKind, Scene, SceneMesh, SceneMeshId, UnitConfidence, Vertex};
use occluview_formats::write::{MeshWriteFormat, MeshWriteReport, MeshWriteWarning};

use crate::app::SceneContext;
use crate::app::state_ui::{AppErrorAction, AppErrorDialog};
use crate::i18n::{LocaleManager, message_id};
use crate::layer_actions::{LayerContextAction, LayerContextRequest};

mod naming;
mod target;

use self::naming::default_layer_export_name;
pub(in crate::app) use self::naming::{
    default_layer_export_stem, normalize_layer_export_path, unique_layer_export_paths,
};
pub(in crate::app) use self::target::{ExportTarget, FreeName, write_to_free_name};

/// Number of vector coordinates.
const VECTOR_COORDINATES: usize = 3;

/// What Save should do with the edited layers.
pub(in crate::app) enum PendingLayerExports {
    Ready {
        scene: Arc<Scene>,
        pending: Vec<(usize, SceneMeshId)>,
    },
    Nothing,
    StrokeInFlight,
}

/// How an interactive save-edited-layers pass ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum SaveEditedLayersOutcome {
    AllSaved,
    /// A dialog was canceled, an export failed, or a stroke is landing.
    Aborted,
    NothingToSave,
}

impl SceneContext<'_> {
    pub(in crate::app) fn save_layer_export_dialog(
        &mut self,
        scene: &Scene,
        paths: &[PathBuf],
        request: LayerContextRequest,
    ) -> bool {
        let ctx = self.ui.repaint_ctx.clone();
        if self.refuse_export_during_stroke(&ctx) {
            return false;
        }
        let default_format = match scene.meshes().get(request.index) {
            Some(entry) if entry.id() == request.layer_id => representable_export_format(
                automatic_export_format(paths, request.index, &entry.mesh),
                &entry.mesh,
            ),
            _ => MeshWriteFormat::PlyBinaryLittleEndian,
        };
        let default_name = default_layer_export_name(paths, scene, request.index, default_format);
        if scene
            .meshes()
            .get(request.index)
            .is_some_and(has_unconfirmed_units)
        {
            let reason = self.ui.locale.tr(message_id!("export-units-unconfirmed"));
            return self.report_layer_export_error(Path::new(&default_name), anyhow!(reason));
        }
        let mut dialog =
            layer_export_file_dialog(default_format, &self.ui.locale).set_file_name(default_name);
        if let Some(directory) = default_layer_export_directory(
            paths,
            request.index,
            self.persistence.last_export_dir.as_deref(),
        ) {
            dialog = dialog.set_directory(directory);
        }

        let Some(selected_path) = dialog.save_file() else {
            return false;
        };
        let target = ExportTarget::from_dialog(selected_path, default_format);

        match write_layer_export_to_path(scene, request, &target, &self.ui.locale) {
            Ok((path, report)) => self.finish_layer_export_success(scene, request, &path, report),
            Err(error) => self.report_layer_export_error(target.path(), error),
        }
    }

    fn finish_layer_export_success(
        &mut self,
        scene: &Scene,
        request: LayerContextRequest,
        path: &Path,
        report: MeshWriteReport,
    ) -> bool {
        self.document.forget_unsaved_edits(&[request.layer_id]);
        self.remember_export_directory(path);
        let warnings = mesh_export_warning_summary(&report.warnings, &self.ui.locale);
        let name = self
            .layer_display_name(request.layer_id)
            .unwrap_or_else(|| {
                let position = scene
                    .meshes()
                    .iter()
                    .position(|entry| entry.id() == request.layer_id)
                    .map_or(1, |index| index + 1);
                self.ui.locale.tr_with(
                    crate::i18n::message_id!("layer-unnamed"),
                    &[("n", &position.to_string())],
                )
            });
        let aligned = moved_from_source(scene, request);
        let format_label = mesh_export_format_label(report.format).to_owned();
        let path_text = path.display().to_string();
        let status_key = match (aligned, warnings.is_some()) {
            (true, false) => crate::i18n::message_id!("mesh-exported-aligned"),
            (true, true) => crate::i18n::message_id!("mesh-exported-aligned-warnings"),
            (false, false) => crate::i18n::message_id!("mesh-exported-unmoved"),
            (false, true) => crate::i18n::message_id!("mesh-exported-unmoved-warnings"),
        };
        self.scene_ui.status_message = Some(self.ui.locale.tr_with(
            status_key,
            &[
                ("name", name.as_str()),
                ("format", format_label.as_str()),
                ("warnings", warnings.as_deref().unwrap_or("")),
                ("path", path_text.as_str()),
            ],
        ));
        true
    }

    fn report_layer_export_error(&mut self, path: &Path, error: anyhow::Error) -> bool {
        let summary = self.ui.locale.tr_with(
            crate::i18n::message_id!("mesh-export-failed-summary"),
            &[("detail", &format!("{error:#}"))],
        );
        self.scene_ui.status_message = Some(summary.clone());
        self.ui.app_error = Some(AppErrorDialog {
            title: self.ui.locale.tr(message_id!("mesh-export-failed-title")),
            summary,
            details: format!(
                "{}\n\n{}\n{}\n\n{}\n{error:#}",
                self.ui
                    .locale
                    .tr(message_id!("mesh-export-failed-details-heading")),
                self.ui.locale.tr(message_id!("detail-path-label")),
                path.display(),
                self.ui.locale.tr(message_id!("detail-error-label")),
            ),
            action: AppErrorAction::None,
        });
        false
    }

    /// Remember where an export landed for the next layer without a file of its own.
    pub(in crate::app) fn remember_export_directory(&mut self, written: &Path) {
        let Some(parent) = written.parent().filter(|dir| !dir.as_os_str().is_empty()) else {
            return;
        };
        self.remember_export_folder(parent);
    }

    /// Record `directory` as the export folder; persisted when the setting is on.
    pub(in crate::app) fn remember_export_folder(&mut self, directory: &Path) {
        self.persistence.last_export_dir = Some(directory.to_path_buf());
        if self.persistence.settings.remember_export_dir {
            self.persistence.settings.last_export_dir = directory.to_str().map(str::to_owned);
            self.persistence.settings_persistence.mark_dirty();
        }
    }

    /// Refuse an export mid-stroke and ask the worker to commit first; true when the
    /// caller must stop.
    pub(in crate::app) fn refuse_export_during_stroke(&mut self, ctx: &egui::Context) -> bool {
        if !self.document.unsaved_sculpt_stroke {
            return false;
        }
        // The commit result is not needed; the export is refused either way.
        let _ = self.commit_sculpt_stroke(ctx);
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("edit-session-busy")),
        );
        true
    }

    /// Collect edited layers for Save, committing a held Align drag first.
    pub(in crate::app) fn pending_layer_exports(&mut self) -> PendingLayerExports {
        let Some(scene) = self.document.scene.clone() else {
            return PendingLayerExports::Nothing;
        };
        self.finish_align_drag();
        if self.document.unsaved_sculpt_stroke {
            let ctx = self.ui.repaint_ctx.clone();
            // The commit result is not needed; pending exports still defer.
            let _ = self.commit_sculpt_stroke(&ctx);
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("edit-session-busy")),
            );
            return PendingLayerExports::StrokeInFlight;
        }
        let scene = self.document.scene.clone().unwrap_or(scene);
        let pending: Vec<(usize, SceneMeshId)> = scene
            .meshes()
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.document.unsaved_edit_layer_ids.contains(&entry.id()))
            .map(|(index, entry)| (index, entry.id()))
            .collect();
        if pending.is_empty() {
            self.document.clear_unsaved_mesh_edits();
            return PendingLayerExports::Nothing;
        }
        PendingLayerExports::Ready { scene, pending }
    }

    /// Export each edited layer through its own dialog; the first cancel or failed
    /// write aborts the rest.
    pub(in crate::app) fn save_edited_layers_flow(&mut self) -> SaveEditedLayersOutcome {
        let (scene, pending) = match self.pending_layer_exports() {
            PendingLayerExports::Ready { scene, pending } => (scene, pending),
            PendingLayerExports::Nothing => return SaveEditedLayersOutcome::NothingToSave,
            PendingLayerExports::StrokeInFlight => return SaveEditedLayersOutcome::Aborted,
        };
        let paths = self.document.current_paths.clone();
        for (index, layer_id) in pending {
            let request = LayerContextRequest {
                index,
                layer_id,
                action: LayerContextAction::ExportLayer,
            };
            if !self.save_layer_export_dialog(scene.as_ref(), &paths, request) {
                return SaveEditedLayersOutcome::Aborted;
            }
        }
        if self.document.unsaved_edit_layer_ids.is_empty() {
            SaveEditedLayersOutcome::AllSaved
        } else {
            SaveEditedLayersOutcome::Aborted
        }
    }
}

fn moved_from_source(scene: &Scene, request: LayerContextRequest) -> bool {
    scene
        .meshes()
        .get(request.index)
        .filter(|entry| entry.id() == request.layer_id)
        .is_some_and(|entry| entry.transform != Affine3A::IDENTITY)
}

fn write_layer_export_to_path(
    scene: &Scene,
    request: LayerContextRequest,
    target: &ExportTarget,
    locale: &LocaleManager,
) -> Result<(PathBuf, MeshWriteReport)> {
    if request.action != LayerContextAction::ExportLayer {
        bail!("{}", locale.tr(message_id!("mesh-export-invalid-action")));
    }

    let Some(entry) = scene.meshes().get(request.index) else {
        bail!(
            "{}",
            locale.tr_with(
                message_id!("mesh-export-layer-unavailable"),
                &[("index", &request.index.saturating_add(1).to_string())],
            )
        );
    };
    if entry.id() != request.layer_id {
        bail!("{}", locale.tr(message_id!("mesh-export-identity-changed")));
    }

    if has_unconfirmed_units(entry) {
        bail!("{}", locale.tr(message_id!("export-units-unconfirmed")));
    }

    let format = mesh_export_format_from_path(target.path(), locale)?;
    target
        .write(&posed_mesh(entry), format, locale)
        .with_context(|| format!("writing {}", target.path().display()))
}

/// Whether the size of the layer is still a guess. An exported file is read as millimeters and
/// Repair welds by a step in millimeters, so such a layer is neither written nor repaired.
pub(in crate::app) fn has_unconfirmed_units(entry: &SceneMesh) -> bool {
    entry.import_units().confidence == UnitConfidence::Ambiguous
}

/// The layer's mesh with its scene transform applied to positions and normals.
pub(in crate::app) fn posed_mesh(entry: &SceneMesh) -> Mesh {
    if entry.transform == Affine3A::IDENTITY {
        return (*entry.mesh).clone();
    }
    let affine = double_affine(entry.transform);
    let normal_basis = affine.matrix3.inverse().transpose();
    let vertices: Vec<Vertex> = entry
        .mesh
        .vertices()
        .iter()
        .map(|vertex| {
            let mut posed = *vertex;
            posed.position = affine
                .transform_point3(double_vec(vertex.position))
                .as_vec3()
                .to_array();
            posed.normal = (normal_basis * double_vec(vertex.normal))
                .normalize_or_zero()
                .as_vec3()
                .to_array();
            posed
        })
        .collect();

    let name = entry.mesh.name().map(str::to_owned);
    if entry.mesh.is_point_cloud() {
        let mut posed = Mesh::point_cloud(name, vertices);
        posed.inherit_uv_channel(&entry.mesh);
        return posed;
    }
    // The posed normals are the layer's own; writing them out must not join them again.
    let Ok(mut posed) = Mesh::new_preserving_sculpt_normals(
        name.clone(),
        vertices.clone(),
        entry.mesh.indices().to_vec(),
    ) else {
        let mut posed = Mesh::point_cloud(name, vertices);
        posed.inherit_uv_channel(&entry.mesh);
        return posed;
    };
    posed.inherit_uv_channel(&entry.mesh);
    if let Some(texture) = entry.mesh.texture() {
        posed.set_texture(texture.clone());
    }
    posed
}

fn double_affine(transform: Affine3A) -> DAffine3 {
    let basis = transform.matrix3;
    DAffine3::from_mat3_translation(
        DMat3::from_cols(
            basis.x_axis.as_dvec3(),
            basis.y_axis.as_dvec3(),
            basis.z_axis.as_dvec3(),
        ),
        transform.translation.as_dvec3(),
    )
}

fn double_vec(value: [f32; VECTOR_COORDINATES]) -> DVec3 {
    DVec3::new(
        f64::from(value[0]),
        f64::from(value[1]),
        f64::from(value[2]),
    )
}

fn mesh_export_format_for_extension(extension: &str) -> Option<MeshWriteFormat> {
    match extension.to_ascii_lowercase().as_str() {
        "ply" => Some(MeshWriteFormat::PlyBinaryLittleEndian),
        "stl" => Some(MeshWriteFormat::StlBinary),
        "obj" => Some(MeshWriteFormat::Obj),
        _ => None,
    }
}

pub(in crate::app) fn mesh_export_format_from_path(
    path: &Path,
    locale: &LocaleManager,
) -> Result<MeshWriteFormat> {
    let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
        bail!(
            "{}",
            locale.tr(message_id!("mesh-export-unsupported-format-none"))
        );
    };

    if let Some(format) = mesh_export_format_for_extension(extension) {
        return Ok(format);
    }
    let extension = extension.to_ascii_lowercase();
    bail!(
        "{}",
        locale.tr_with(
            message_id!("mesh-export-unsupported-format"),
            &[("extension", extension.as_str())],
        )
    )
}

fn mesh_export_format_label(format: MeshWriteFormat) -> &'static str {
    match format {
        MeshWriteFormat::StlBinary => "STL",
        MeshWriteFormat::PlyBinaryLittleEndian => "PLY",
        MeshWriteFormat::Obj => "OBJ",
    }
}

pub(in crate::app) fn layer_export_file_dialog(
    default_format: MeshWriteFormat,
    locale: &LocaleManager,
) -> rfd::FileDialog {
    let formats = match default_format {
        MeshWriteFormat::StlBinary => [
            MeshWriteFormat::StlBinary,
            MeshWriteFormat::PlyBinaryLittleEndian,
            MeshWriteFormat::Obj,
        ],
        MeshWriteFormat::PlyBinaryLittleEndian => [
            MeshWriteFormat::PlyBinaryLittleEndian,
            MeshWriteFormat::StlBinary,
            MeshWriteFormat::Obj,
        ],
        MeshWriteFormat::Obj => [
            MeshWriteFormat::Obj,
            MeshWriteFormat::PlyBinaryLittleEndian,
            MeshWriteFormat::StlBinary,
        ],
    };

    formats
        .into_iter()
        .fold(rfd::FileDialog::new(), |dialog, format| match format {
            MeshWriteFormat::StlBinary => {
                dialog.add_filter(locale.tr(message_id!("dialog-filter-stl-mesh")), &["stl"])
            }
            MeshWriteFormat::PlyBinaryLittleEndian => {
                dialog.add_filter(locale.tr(message_id!("dialog-filter-ply-mesh")), &["ply"])
            }
            MeshWriteFormat::Obj => {
                dialog.add_filter(locale.tr(message_id!("dialog-filter-obj-mesh")), &["obj"])
            }
        })
}

fn exact_layer_source_path(paths: &[PathBuf], index: usize) -> Option<&Path> {
    paths
        .get(index)
        .map(PathBuf::as_path)
        .filter(|path| !path.as_os_str().is_empty())
}

fn nearest_layer_source_path(paths: &[PathBuf], index: usize) -> Option<&Path> {
    let non_empty = |path: &&PathBuf| !path.as_os_str().is_empty();
    paths
        .get(..index)
        .and_then(|before| before.iter().rev().find(non_empty))
        .or_else(|| {
            paths
                .get(index.saturating_add(1)..)
                .and_then(|after| after.iter().find(non_empty))
        })
        .map(PathBuf::as_path)
}

fn source_path_for_export_defaults(paths: &[PathBuf], index: usize) -> Option<&Path> {
    exact_layer_source_path(paths, index).or_else(|| nearest_layer_source_path(paths, index))
}

fn mesh_export_format_from_source_path(path: &Path) -> Option<MeshWriteFormat> {
    let extension = path.extension()?.to_str()?;
    mesh_export_format_for_extension(extension)
}

/// The format a layer is saved in: its source format when writable, else by payload.
pub(in crate::app) fn automatic_export_format(
    paths: &[PathBuf],
    index: usize,
    mesh: &Mesh,
) -> MeshWriteFormat {
    source_path_for_export_defaults(paths, index)
        .and_then(mesh_export_format_from_source_path)
        .map_or_else(
            || format_for_mesh_payload(mesh),
            |source| source_format_that_carries(source, mesh),
        )
}

fn stl_loses_payload(mesh: &Mesh) -> bool {
    mesh.texture().is_some() || mesh.has_vertex_colors() || mesh.has_uvs()
}

/// PLY when the scan holds color, UVs, or a texture atlas, or is not a triangle mesh; else STL.
pub(in crate::app) fn format_for_mesh_payload(mesh: &Mesh) -> MeshWriteFormat {
    if mesh.kind() != MeshKind::TriangleMesh || stl_loses_payload(mesh) {
        MeshWriteFormat::PlyBinaryLittleEndian
    } else {
        MeshWriteFormat::StlBinary
    }
}

fn source_format_that_carries(source: MeshWriteFormat, mesh: &Mesh) -> MeshWriteFormat {
    match source {
        MeshWriteFormat::Obj if mesh.texture().is_some() => MeshWriteFormat::PlyBinaryLittleEndian,
        _ => representable_export_format(source, mesh),
    }
}

/// STL falls back to PLY where the payload or geometry kind needs it.
pub(in crate::app) fn representable_export_format(
    format: MeshWriteFormat,
    mesh: &Mesh,
) -> MeshWriteFormat {
    if format == MeshWriteFormat::StlBinary
        && format_for_mesh_payload(mesh) != MeshWriteFormat::StlBinary
    {
        return MeshWriteFormat::PlyBinaryLittleEndian;
    }
    format
}

fn export_directory_candidates(
    paths: &[PathBuf],
    index: usize,
    last_export_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let parent_of = |path: Option<&Path>| {
        path.and_then(Path::parent)
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
    };
    let candidates: Vec<PathBuf> = [
        parent_of(exact_layer_source_path(paths, index)),
        parent_of(nearest_layer_source_path(paths, index)),
        last_export_dir
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(Path::to_path_buf),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut unique: Vec<PathBuf> = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        if !unique.contains(&candidate) {
            unique.push(candidate);
        }
    }
    unique
}

fn first_existing_directory(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|dir| dir.is_dir())
}

pub(in crate::app) fn default_layer_export_directory(
    paths: &[PathBuf],
    index: usize,
    last_export_dir: Option<&Path>,
) -> Option<PathBuf> {
    first_existing_directory(export_directory_candidates(paths, index, last_export_dir))
}

pub(in crate::app) fn mesh_write_extension(format: MeshWriteFormat) -> &'static str {
    match format {
        MeshWriteFormat::StlBinary => "stl",
        MeshWriteFormat::PlyBinaryLittleEndian => "ply",
        MeshWriteFormat::Obj => "obj",
    }
}

pub(in crate::app) fn append_mesh_export_warnings(
    mut status: String,
    warnings: Option<&str>,
    locale: &LocaleManager,
) -> String {
    let Some(warnings) = warnings else {
        return status;
    };
    let suffix = locale.tr_with(
        crate::i18n::message_id!("mesh-export-warnings"),
        &[("warnings", warnings)],
    );
    status.push_str(" · ");
    status.push_str(&suffix);
    status
}

pub(in crate::app) fn mesh_export_warning_summary(
    warnings: &[MeshWriteWarning],
    locale: &LocaleManager,
) -> Option<String> {
    let labels: Vec<String> = warnings
        .iter()
        .map(|warning| match warning {
            MeshWriteWarning::VertexColorsNotWritten => {
                locale.tr(crate::i18n::message_id!("mesh-warning-vertex-colors"))
            }
            MeshWriteWarning::UvsNotWritten => {
                locale.tr(crate::i18n::message_id!("mesh-warning-uvs"))
            }
            MeshWriteWarning::TextureImageNotWritten => {
                locale.tr(crate::i18n::message_id!("mesh-warning-texture-image"))
            }
            MeshWriteWarning::VertexAlphaNotWritten => {
                locale.tr(crate::i18n::message_id!("mesh-warning-vertex-alpha"))
            }
        })
        .collect();
    (!labels.is_empty()).then(|| labels.join(", "))
}

#[cfg(test)]
mod tests;
