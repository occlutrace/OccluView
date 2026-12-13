//! Layer-context action dispatch: routes whole-mesh, visible-selection,
//! structural, repair and undo/redo requests, and holds the shared helpers.

mod repair;
mod selection_batch;
mod selection_ops;
mod cut_separate;
#[cfg(test)]
pub(super) use cut_separate::clone_layer_with_mesh;
#[cfg(test)]
mod tests;
mod undo_redo;
mod units;
pub(super) mod whole_mesh;

pub(super) use undo_redo::{
    apply_last_mesh_edit_redo_with_status, apply_last_mesh_edit_undo_with_status,
};

use super::{
    layer_actions, layers_overlay, LayerContextAction, LayerContextApply, LayerContextRequest,
    PathBuf, Scene, SceneContext,
};
use super::{
    state_document::DocumentState, state_ui::SceneUiState, AppErrorAction, AppErrorDialog,
};
use crate::edit_mode::{EditModeController, EditSessionStartFailure, EditSessionToken};
use occluview_core::{CoreError, SceneMesh, SceneMeshId};
use repair::apply_layer_repair_action_with_status;
use selection_ops::apply_visible_selection_batch_with_status;
pub(crate) use selection_ops::{selection_batch_status, SelectionActionOptions};

#[cfg(test)]
pub(crate) use selection_batch::apply_visible_selected_face_mesh_edit_action_for_test;
pub(crate) use selection_batch::apply_visible_selected_face_mesh_edit_action_with_limit;
use undo_redo::apply_layer_undo_with_status;
use whole_mesh::apply_layer_mesh_edit_action_with_status;

#[derive(Clone, Copy)]
struct SelectedFaceEditContext {
    index: usize,
    layer_id: SceneMeshId,
    token: EditSessionToken,
}

pub(super) fn apply_layer_context_action_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
    request: LayerContextRequest,
) -> LayerContextApply {
    if app.tools.bridge_split_active() && request.action != LayerContextAction::EditMesh {
        app.scene_ui.status_message =
            Some(app.ui.locale.tr(crate::i18n::message_id!("bridge-busy")));
        return LayerContextApply::default();
    }

    if app.tools.sculpt.is_busy()
        && matches!(
            request.action,
            LayerContextAction::DeleteSelectedFaces
                | LayerContextAction::CropToSelectedFaces
                | LayerContextAction::CutSelectionToNewLayer
                | LayerContextAction::SeparateSelectedComponents
                | LayerContextAction::CloseHoles
                | LayerContextAction::InvertNormals
                | LayerContextAction::RepairMesh
        )
    {
        app.scene_ui.status_message = Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-finishing")),
        );
        return LayerContextApply::default();
    }

    if request.action == LayerContextAction::UndoLastMeshEdit {
        return apply_layer_undo_with_status(app, scene, paths, request);
    }

    if request.action == LayerContextAction::BridgeSplit {
        app.begin_bridge_split_from_layer(scene, request.layer_id);
        return LayerContextApply::default();
    }

    if request.action == LayerContextAction::EditMesh {
        begin_face_selection_with_status(app, scene, paths, request);
        return LayerContextApply::default();
    }

    if matches!(
        request.action,
        LayerContextAction::DeleteSelectedFaces
            | LayerContextAction::CropToSelectedFaces
            | LayerContextAction::CutSelectionToNewLayer
            | LayerContextAction::SeparateSelectedComponents
    ) {
        // Delete, Crop, Cut and Separate act on every visible layer that carries
        // marked faces, matching the Mesh Editor buttons.
        return apply_visible_selection_batch_with_status(app, scene, paths, request);
    }

    if matches!(
        request.action,
        LayerContextAction::CloseHoles | LayerContextAction::InvertNormals
    ) {
        return apply_layer_mesh_edit_action_with_status(app, scene, paths, request);
    }

    if request.action == LayerContextAction::RepairMesh {
        return apply_layer_repair_action_with_status(app, scene, paths, request);
    }

    // Contacts measure and paint rather than edit the mesh, so they dispatch
    // through the contact tool, not an edit session.
    if matches!(
        request.action,
        LayerContextAction::Contacts | LayerContextAction::HideContacts
    ) {
        app.apply_contact_context_action(scene, request);
        return LayerContextApply::default();
    }

    if request.action == LayerContextAction::ExportLayer {
        app.save_layer_export_dialog(scene, paths, request);
        return LayerContextApply::default();
    }

    if matches!(
        request.action,
        LayerContextAction::ConfirmMillimeters | LayerContextAction::ConfirmMeters
    ) {
        return app.confirm_layer_units(scene, request);
    }

    if request.action != LayerContextAction::Remove {
        return layer_actions::apply_layer_context_action(scene, request);
    }

    let Some((_, removed_label)) = resolve_layer(scene, paths, &request, &app.ui.locale) else {
        return LayerContextApply::default();
    };
    let apply = layer_actions::apply_layer_context_action(scene, request);
    if apply.scene_changed {
        app.scene_ui.status_message = Some(app.ui.locale.tr_with(
            crate::i18n::message_id!("layer-removed"),
            &[("label", &removed_label)],
        ));
    }
    apply
}

fn begin_face_selection_with_status(
    app: &mut SceneContext<'_>,
    scene: &Scene,
    paths: &[PathBuf],
    request: LayerContextRequest,
) {
    let Some((entry, layer_label)) = resolve_layer(scene, paths, &request, &app.ui.locale) else {
        return;
    };
    let switching_target = app.document.edit_mode.selected_layer_id() != Some(entry.id());
    let starting_session = !app.document.edit_mode.has_active_session();
    if app.begin_mesh_edit_session(entry.id()) {
        if switching_target {
            // A lasso's screen points belong to the previous mesh; switching
            // targets clears them.
            app.document.mesh_selection_drag = None;
        }
        app.render.invalidation.selection_changed();
        // Prearm the sculpt session while the operator chooses an action, so the
        // first stroke does not wait for the weld and the editor UI stays responsive.
        app.prepare_armed_sculpt_session();
        app.scene_ui.status_message = Some(app.ui.locale.tr_with(
            crate::i18n::message_id!("layer-face-selection"),
            &[("label", &layer_label)],
        ));
    } else {
        if starting_session {
            app.document.discard_edit_metadata();
        }
        let history_unavailable = matches!(
            app.document.edit_mode.take_session_start_failure(),
            Some(EditSessionStartFailure::HistoryCapacityUnavailable)
        );
        app.scene_ui.status_message = Some(if history_unavailable {
            app.ui
                .locale
                .tr(crate::i18n::message_id!("workspace-history-budget"))
        } else {
            app.ui.locale.tr_with(
                crate::i18n::message_id!("select-faces-cannot"),
                &[("layer", &layer_label)],
            )
        });
    }
}

/// Resolve a request's layer index and id against the live scene and build its
/// display label.
pub(super) fn resolve_layer<'s>(
    scene: &'s Scene,
    paths: &[PathBuf],
    request: &LayerContextRequest,
    locale: &crate::i18n::LocaleManager,
) -> Option<(&'s SceneMesh, String)> {
    let entry = scene.meshes().get(request.index)?;
    if entry.id() != request.layer_id {
        return None;
    }
    Some((
        entry,
        layers_overlay::layer_label(paths, entry, request.index, locale),
    ))
}

/// Append the "not undoable" note when the last edit's pre-op snapshot was
/// skipped as oversized.
///
/// Canonical English: "{status} (not undoable: snapshot too large)", sent as
/// one `edit-locked-status` message so no language freezes English word order.
pub(super) fn with_undoable_note(
    edit_mode: &EditModeController,
    locale: &crate::i18n::LocaleManager,
    status: String,
) -> String {
    if edit_mode.last_edit_undoable() {
        status
    } else {
        locale.tr_with(
            crate::i18n::message_id!("edit-locked-status"),
            &[("status", &status)],
        )
    }
}

/// Result of one token-based layer edit, consumed by [`commit_layer_edit`].
pub(super) enum LayerEditResolution {
    /// Applied; `changed` selects the undoable commit (unsaved-tracked,
    /// undoability-noted status) from the content no-op (snapshot discarded,
    /// status as written).
    Applied { changed: bool, status: String },
    /// Refused by the kernel; rendered into the shared failure dialog.
    Failed {
        error: CoreError,
        layer_label: String,
    },
}

/// Refuse the edit because another session is busy.
pub(super) fn refuse_busy_layer_edit(
    scene_ui: &mut SceneUiState,
    locale: &crate::i18n::LocaleManager,
) -> LayerContextApply {
    let busy = locale.tr(crate::i18n::message_id!("repair-edit-busy"));
    scene_ui.status_message = Some(busy);
    LayerContextApply::default()
}

/// Commit one resolved layer edit: finish the session, mark the layer unsaved
/// when content changed, set the status message, and open the error dialog on
/// failure.
#[allow(clippy::too_many_arguments)]
pub(super) fn commit_layer_edit(
    document: &mut DocumentState,
    scene_ui: &mut SceneUiState,
    locale: &crate::i18n::LocaleManager,
    app_error: &mut Option<AppErrorDialog>,
    token: EditSessionToken,
    layer_id: SceneMeshId,
    resolution: LayerEditResolution,
) {
    match resolution {
        LayerEditResolution::Applied {
            changed: true,
            status,
        } => {
            document.mark_mesh_edits_unsaved(layer_id);
            let _ = document.edit_mode.finish_layer_edit_success(token);
            scene_ui.status_message = Some(with_undoable_note(&document.edit_mode, locale, status));
        }
        LayerEditResolution::Applied {
            changed: false,
            status,
        } => {
            let _ = document.edit_mode.finish_layer_edit_noop(token);
            scene_ui.status_message = Some(status);
        }
        LayerEditResolution::Failed { error, layer_label } => {
            let summary = locale.tr_with(
                crate::i18n::message_id!("repair-edit-failed-summary"),
                &[("detail", &error.to_string())],
            );
            let _ = document
                .edit_mode
                .finish_layer_edit_error(token, error.to_string());
            scene_ui.status_message = Some(summary.clone());
            let title = locale.tr(crate::i18n::message_id!("repair-edit-failed-title"));
            *app_error = Some(AppErrorDialog {
                title,
                summary,
                details: format!("Layer edit failed\n\nLayer:\n{layer_label}\n\nError:\n{error:#}"),
                action: AppErrorAction::None,
            });
        }
    }
}
