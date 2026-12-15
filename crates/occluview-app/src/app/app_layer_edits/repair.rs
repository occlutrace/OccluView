//! Whole-layer Repair: runs the mesh-edit repair pipeline as one undo step and
//! reports per-pass counts; a content no-op leaves no undo step.

use std::path::PathBuf;
use std::sync::Arc;

use occluview_core::{CoreError, Scene};
use occluview_mesh_edit::{repair_mesh_in_mesh, RepairOptions, RepairReport};

use crate::app::SceneContext;
use crate::edit_mode::EditModeCommand;
use crate::i18n::{LocaleManager, MessageId};
use crate::layer_actions::{LayerContextApply, LayerContextRequest};

use super::{resolve_layer, structural_apply};

pub(super) enum LayerRepairOutcome {
    /// The request no longer names a live layer.
    Stale,
    /// Nothing to fix; the mesh is untouched.
    Clean(RepairReport),
    /// The layer's mesh was replaced.
    Repaired(RepairReport),
}

pub(super) fn apply_layer_repair_action_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
    request: LayerContextRequest,
) -> LayerContextApply {
    let Some((entry, layer_label)) = resolve_layer(scene, paths, &request, &app.ui.locale) else {
        return LayerContextApply::default();
    };
    let Some(token) = app
        .document
        .edit_mode
        .begin_layer_edit(entry, EditModeCommand::RepairMesh)
    else {
        return super::refuse_busy_layer_edit(app.scene_ui, &app.ui.locale);
    };

    // Repair always runs on the whole layer; the live face selection is ignored.
    match apply_layer_repair_action(scene, request) {
        Ok(LayerRepairOutcome::Repaired(report)) => {
            let status = repaired_status(&layer_label, &report, &app.ui.locale);
            super::commit_layer_edit(
                app.document,
                app.scene_ui,
                &app.ui.locale,
                &mut app.ui.app_error,
                token,
                request.layer_id,
                super::LayerEditResolution::Applied {
                    changed: true,
                    status,
                },
            );
            app.scene_ui.repair_report.present(&layer_label, report);
            structural_apply()
        }
        Ok(LayerRepairOutcome::Clean(report)) => {
            // A content no-op keeps the mesh and leaves the session clean.
            let status = clean_mesh_status(&layer_label, &report, &app.ui.locale);
            super::commit_layer_edit(
                app.document,
                app.scene_ui,
                &app.ui.locale,
                &mut app.ui.app_error,
                token,
                request.layer_id,
                super::LayerEditResolution::Applied {
                    changed: false,
                    status,
                },
            );
            app.scene_ui.repair_report.present(&layer_label, report);
            LayerContextApply::default()
        }
        Ok(LayerRepairOutcome::Stale) => {
            let _ = app.document.edit_mode.finish_edit_noop(token);
            LayerContextApply::default()
        }
        Err(error) => {
            super::commit_layer_edit(
                app.document,
                app.scene_ui,
                &app.ui.locale,
                &mut app.ui.app_error,
                token,
                request.layer_id,
                super::LayerEditResolution::Failed { error, layer_label },
            );
            LayerContextApply::default()
        }
    }
}

/// Run the repair pipeline on the live scene entry; a no-op is not re-uploaded.
pub(super) fn apply_layer_repair_action(
    scene: &mut Scene,
    request: LayerContextRequest,
) -> Result<LayerRepairOutcome, CoreError> {
    let Some(entry) = scene.meshes_mut().get_mut(request.index) else {
        return Ok(LayerRepairOutcome::Stale);
    };
    if entry.id() != request.layer_id {
        return Ok(LayerRepairOutcome::Stale);
    }

    let result = repair_mesh_in_mesh(&entry.mesh, RepairOptions::default())?;
    if !result.report.changed_content() {
        return Ok(LayerRepairOutcome::Clean(result.report));
    }
    entry.mesh = Arc::new(result.mesh);
    Ok(LayerRepairOutcome::Repaired(result.report))
}

pub(super) fn repaired_status(
    layer_label: &str,
    report: &RepairReport,
    locale: &LocaleManager,
) -> String {
    let mut parts = repair_parts(report, locale);
    let skipped = report.warnings.len();
    if skipped > 0 {
        parts.push(locale.tr_plural(
            crate::i18n::message_id!("repair-toast-skipped"),
            &[],
            &[("count", skipped)],
        ));
    }
    locale.tr_with(
        crate::i18n::message_id!("repair-toast-done"),
        &[("layer", layer_label), ("parts", &parts.join(", "))],
    )
}

pub(super) fn clean_mesh_status(
    layer_label: &str,
    report: &RepairReport,
    locale: &LocaleManager,
) -> String {
    let rims = report.open_rims_left;
    if rims > 0 {
        locale.tr_plural(
            crate::i18n::message_id!("repair-toast-clean-rims"),
            &[("layer", layer_label)],
            &[("count", rims)],
        )
    } else {
        locale.tr_with(
            crate::i18n::message_id!("repair-toast-clean"),
            &[("layer", layer_label)],
        )
    }
}

/// One phrase per non-zero pass count. Debris triangles are counted with the
/// debris components, so `removed_debris_triangles` has no separate phrase.
fn repair_parts(report: &RepairReport, locale: &LocaleManager) -> Vec<String> {
    let entries: [(usize, MessageId); 10] = [
        (
            report.welded_vertices,
            crate::i18n::message_id!("repair-toast-welded"),
        ),
        (
            report.removed_degenerate_triangles,
            crate::i18n::message_id!("repair-toast-slivers"),
        ),
        (
            report.removed_duplicate_triangles,
            crate::i18n::message_id!("repair-toast-duplicate-faces"),
        ),
        (
            report.split_nonmanifold_edges,
            crate::i18n::message_id!("repair-toast-nonmanifold"),
        ),
        (
            report.split_bowtie_vertices,
            crate::i18n::message_id!("repair-toast-bowtie"),
        ),
        (
            report.reoriented_triangles,
            crate::i18n::message_id!("repair-toast-reoriented"),
        ),
        (
            report.flipped_components,
            crate::i18n::message_id!("repair-toast-flipped"),
        ),
        (
            report.removed_debris_components,
            crate::i18n::message_id!("repair-toast-debris"),
        ),
        (
            report.filled_holes,
            crate::i18n::message_id!("repair-toast-pinholes"),
        ),
        (
            report.removed_unreferenced_vertices,
            crate::i18n::message_id!("repair-toast-unused"),
        ),
    ];
    entries
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|&(count, key)| locale.tr_plural(key, &[], &[("count", count)]))
        .collect()
}
