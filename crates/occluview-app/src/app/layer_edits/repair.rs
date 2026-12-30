//! Whole-layer Repair: runs the mesh-edit repair pipeline as one undo step and
//! reports per-pass counts; a content no-op leaves no undo step.

use std::path::PathBuf;

use occluview_core::{CoreError, Scene};
use occluview_mesh_edit::{RepairOptions, RepairReport, repair_mesh_in_mesh};

use crate::app::SceneContext;
use crate::app::layer_export::has_unconfirmed_units;
use crate::edit_mode::EditModeCommand;
use crate::i18n::{LocaleManager, MessageId, message_id};
use crate::layer_actions::{LayerContextApply, LayerContextRequest};

use super::{
    LayerEditCommit, LayerEditResolution, commit_layer_edit, refuse_busy_layer_edit, resolve_layer,
    structural_apply,
};

/// Number of repair count rows shown in the status summary.
const REPAIR_COUNT_ENTRIES: usize = 10;

/// Outcome of running the repair pipeline on one requested layer.
pub(super) enum LayerRepairOutcome {
    /// The request does not name a live layer.
    Stale,
    /// No removable defects; mesh untouched.
    Clean(RepairReport),
    /// The layer's mesh was replaced.
    Repaired(RepairReport),
}

/// Repair the requested layer, commit the outcome and set the status line. The weld step is in
/// millimeters, so a layer whose size is still a guess is refused, as it is on export.
pub(super) fn apply_layer_repair_action_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
    request: LayerContextRequest,
) -> LayerContextApply {
    let Some((entry, layer_label)) = resolve_layer(scene, paths, &request, &app.ui.locale) else {
        return LayerContextApply::default();
    };
    if has_unconfirmed_units(entry) {
        app.scene_ui.status_message = Some(app.ui.locale.tr_with(
            message_id!("repair-units-unconfirmed"),
            &[("layer", &layer_label)],
        ));
        return LayerContextApply::default();
    }
    let Some(token) = app
        .document
        .edit_mode
        .begin_layer_edit(entry, EditModeCommand::RepairMesh)
    else {
        return refuse_busy_layer_edit(app.scene_ui, &app.ui.locale);
    };

    // Repair always runs on the whole layer; the live face selection is ignored.
    let (report, changed) = match apply_layer_repair_action(scene, request) {
        Ok(LayerRepairOutcome::Repaired(report)) => (report, true),
        // A content no-op keeps the mesh and leaves the session clean.
        Ok(LayerRepairOutcome::Clean(report)) => (report, false),
        Ok(LayerRepairOutcome::Stale) => {
            let finish = app.document.edit_mode.finish_edit_noop(token);
            if finish != crate::edit_mode::BusyFinish::Applied {
                tracing::warn!(?finish, "repair noop finish did not apply");
            }
            return LayerContextApply::default();
        }
        Err(error) => {
            commit_layer_edit(LayerEditCommit {
                document: app.document,
                scene_ui: app.scene_ui,
                locale: &app.ui.locale,
                app_error: &mut app.ui.app_error,
                token,
                layer_id: request.layer_id,
                resolution: LayerEditResolution::Failed { error, layer_label },
            });
            return LayerContextApply::default();
        }
    };
    let status = if changed {
        repaired_status(&layer_label, &report, &app.ui.locale)
    } else {
        clean_mesh_status(&layer_label, &report, &app.ui.locale)
    };
    commit_layer_edit(LayerEditCommit {
        document: app.document,
        scene_ui: app.scene_ui,
        locale: &app.ui.locale,
        app_error: &mut app.ui.app_error,
        token,
        layer_id: request.layer_id,
        resolution: LayerEditResolution::Applied { changed, status },
    });
    app.scene_ui.repair_report.present(&layer_label, report);
    if changed {
        structural_apply()
    } else {
        LayerContextApply::default()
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
    let replacement = entry.with_mesh(result.mesh);
    *entry = replacement;
    Ok(LayerRepairOutcome::Repaired(result.report))
}

/// Status line naming the repaired layer and its non-zero pass counts.
pub(super) fn repaired_status(
    layer_label: &str,
    report: &RepairReport,
    locale: &LocaleManager,
) -> String {
    let mut parts = repair_parts(report, locale);
    let skipped = report.warnings.len();
    if skipped > 0 {
        parts.push(locale.tr_plural(
            message_id!("repair-toast-skipped"),
            &[],
            &[("count", skipped)],
        ));
    }
    locale.tr_with(
        message_id!("repair-toast-done"),
        &[("layer", layer_label), ("parts", &parts.join(", "))],
    )
}

/// Status line for a mesh with no removable defects, reporting any open rims.
pub(super) fn clean_mesh_status(
    layer_label: &str,
    report: &RepairReport,
    locale: &LocaleManager,
) -> String {
    let rims = report.open_rims_left;
    if rims > 0 {
        locale.tr_plural(
            message_id!("repair-toast-clean-rims"),
            &[("layer", layer_label)],
            &[("count", rims)],
        )
    } else {
        locale.tr_with(message_id!("repair-toast-clean"), &[("layer", layer_label)])
    }
}

/// One phrase per non-zero pass count. Debris triangles are counted with the
/// debris components, so `removed_debris_triangles` has no separate phrase.
fn repair_parts(report: &RepairReport, locale: &LocaleManager) -> Vec<String> {
    let entries: [(usize, MessageId); REPAIR_COUNT_ENTRIES] = [
        (report.welded_vertices, message_id!("repair-toast-welded")),
        (
            report.removed_degenerate_triangles,
            message_id!("repair-toast-slivers"),
        ),
        (
            report.removed_duplicate_triangles,
            message_id!("repair-toast-duplicate-faces"),
        ),
        (
            report.split_nonmanifold_edges,
            message_id!("repair-toast-nonmanifold"),
        ),
        (
            report.split_bowtie_vertices,
            message_id!("repair-toast-bowtie"),
        ),
        (
            report.reoriented_triangles,
            message_id!("repair-toast-reoriented"),
        ),
        (
            report.flipped_components,
            message_id!("repair-toast-flipped"),
        ),
        (
            report.removed_debris_components,
            message_id!("repair-toast-debris"),
        ),
        (report.filled_holes, message_id!("repair-toast-pinholes")),
        (
            report.removed_unreferenced_vertices,
            message_id!("repair-toast-unused"),
        ),
    ];
    entries
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|&(count, key)| locale.tr_plural(key, &[], &[("count", count)]))
        .collect()
}
