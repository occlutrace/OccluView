//! Layer-context action dispatch: whole-mesh actions, visible-selection edits,
//! cut and separate, removal, repair, source-unit confirmation, and undo/redo.

mod cut_separate;

mod removal;

mod repair;

mod selection_batch;

mod selection_ops;

mod undo_redo;

mod units;

mod whole_mesh;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use occluview_core::{CoreError, Scene, SceneMesh, SceneMeshId};

use crate::app::SceneContext;
use crate::app::state_document::DocumentState;
use crate::app::state_ui::{AppErrorAction, AppErrorDialog, SceneUiState};
use crate::edit_mode::{BusyFinish, EditModeController, EditSessionStartFailure, EditSessionToken};
use crate::i18n::LocaleManager;
use crate::layer_actions::{self, LayerContextAction, LayerContextApply, LayerContextRequest};
use crate::layers_overlay;

use repair::apply_layer_repair_action_with_status;
use selection_ops::apply_visible_selection_batch_with_status;
use undo_redo::apply_layer_undo_with_status;
use whole_mesh::apply_layer_mesh_edit_action_with_status;

pub(super) use undo_redo::{
    apply_last_mesh_edit_redo_with_status, apply_last_mesh_edit_undo_with_status,
};

pub(in crate::app) use selection_ops::{SelectionActionOptions, selection_batch_status};

#[cfg(test)]
pub(in crate::app) use selection_batch::apply_visible_selected_face_mesh_edit_action_for_test;

pub(crate) use selection_batch::apply_visible_selected_face_mesh_edit_action_with_limit;

/// Report a scene-level change: a mesh was replaced or the layer set changed.
fn structural_apply() -> LayerContextApply {
    LayerContextApply {
        scene_changed: true,
        structural_scene_change: true,
        ..LayerContextApply::default()
    }
}

/// Start Bridge Split unless the request no longer names the layer it was made for.
fn begin_bridge_split_with_status(
    app: &mut SceneContext<'_>,
    scene: &Scene,
    paths: &[PathBuf],
    request: &LayerContextRequest,
) {
    if resolve_layer(scene, paths, request, &app.ui.locale).is_none() {
        app.scene_ui.status_message = Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("bridge-target-gone")),
        );
        return;
    }
    app.begin_bridge_split_from_layer(scene, request.layer_id);
}

/// Route one layer request to its executor; a busy bridge split refuses all but
/// `EditMesh` and a busy sculpt refuses selection, hole, normal and repair edits.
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
        && (request.action.acts_on_selection()
            || matches!(
                request.action,
                LayerContextAction::CloseHoles
                    | LayerContextAction::InvertNormals
                    | LayerContextAction::RepairMesh
            ))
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
        begin_bridge_split_with_status(app, scene, paths, &request);
        return LayerContextApply::default();
    }

    if request.action == LayerContextAction::EditMesh {
        begin_face_selection_with_status(app, scene, paths, request);
        return LayerContextApply::default();
    }

    if request.action.acts_on_selection() {
        // These act on every visible layer with marked faces, matching the Mesh
        // Editor buttons.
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

    // Contacts measure and paint, so they dispatch through the contact tool.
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

    let Some((entry, removed_label)) = resolve_layer(scene, paths, &request, &app.ui.locale) else {
        return LayerContextApply::default();
    };
    if app.park_removal_of_unsaved_layer(entry.id()) {
        return LayerContextApply::default();
    }
    let apply = layer_actions::apply_layer_context_action(scene, request);
    if apply.scene_changed {
        app.scene_ui.status_message = Some(app.ui.locale.tr_with(
            crate::i18n::message_id!("layer-removed"),
            &[("label", &removed_label)],
        ));
    }
    apply
}

/// Start or switch the face-edit session for one layer request and set the status.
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
            // A lasso's screen points belong to the previous mesh.
            app.document.mesh_selection_drag = None;
        }
        app.render.invalidation.selection_changed();
        // Prearm the sculpt session so the first stroke does not wait for the weld.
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

/// Resolve a request's layer index and id against the live scene and build its label.
fn resolve_layer<'s>(
    scene: &'s Scene,
    paths: &[PathBuf],
    request: &LayerContextRequest,
    locale: &LocaleManager,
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

/// Append the "not undoable" note when the last pre-op snapshot was not stored.
/// One `edit-locked-status` message keeps word order translatable.
fn with_undoable_note(
    edit_mode: &EditModeController,
    locale: &LocaleManager,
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

/// Outcome of one resolved layer edit consumed by `commit_layer_edit`.
enum LayerEditResolution {
    Applied {
        changed: bool,
        status: String,
    },
    Failed {
        error: CoreError,
        layer_label: String,
    },
}

/// Set the busy status message and return an unchanged apply.
fn refuse_busy_layer_edit(
    scene_ui: &mut SceneUiState,
    locale: &LocaleManager,
) -> LayerContextApply {
    let busy = locale.tr(crate::i18n::message_id!("repair-edit-busy"));
    scene_ui.status_message = Some(busy);
    LayerContextApply::default()
}

/// Show a failed selection edit in the status line and the error dialog.
pub(in crate::app) fn report_selection_edit_failure(
    locale: &LocaleManager,
    scene_ui: &mut SceneUiState,
    app_error: &mut Option<AppErrorDialog>,
    error: &CoreError,
) {
    let summary = locale.tr_with(
        crate::i18n::message_id!("edit-apply-failed-summary"),
        &[("detail", &error.to_string())],
    );
    scene_ui.status_message = Some(summary.clone());
    *app_error = Some(AppErrorDialog {
        title: locale.tr(crate::i18n::message_id!("edit-apply-failed-title")),
        summary,
        details: format!(
            "{}\n\n{}\n{error:#}",
            locale.tr(crate::i18n::message_id!(
                "edit-apply-failed-details-heading"
            )),
            locale.tr(crate::i18n::message_id!("detail-error-label")),
        ),
        action: AppErrorAction::None,
    });
}

/// Commit one resolved layer edit: finish the session, mark unsaved, set the
/// status, and open the error dialog on failure.
struct LayerEditCommit<'a> {
    document: &'a mut DocumentState,
    scene_ui: &'a mut SceneUiState,
    locale: &'a LocaleManager,
    app_error: &'a mut Option<AppErrorDialog>,
    token: EditSessionToken,
    layer_id: SceneMeshId,
    resolution: LayerEditResolution,
}

struct LayerEditFinish<'a> {
    document: &'a mut DocumentState,
    scene_ui: &'a mut SceneUiState,
    locale: &'a LocaleManager,
    app_error: &'a mut Option<AppErrorDialog>,
}

impl LayerEditFinish<'_> {
    fn applied_changed(&mut self, token: EditSessionToken, layer_id: SceneMeshId, status: String) {
        self.document.mark_mesh_edits_unsaved(layer_id);
        let finish = self.document.edit_mode.finish_layer_edit_success(token);
        if finish != BusyFinish::Applied {
            tracing::warn!(?finish, "layer edit success finish did not apply");
        }
        self.scene_ui.status_message = Some(with_undoable_note(
            &self.document.edit_mode,
            self.locale,
            status,
        ));
    }

    fn applied_unchanged(&mut self, token: EditSessionToken, status: String) {
        let finish = self.document.edit_mode.finish_edit_noop(token);
        if finish != BusyFinish::Applied {
            tracing::warn!(?finish, "layer edit noop finish did not apply");
        }
        self.scene_ui.status_message = Some(status);
    }

    fn failed(&mut self, token: EditSessionToken, error: CoreError, layer_label: String) {
        let summary = self.locale.tr_with(
            crate::i18n::message_id!("repair-edit-failed-summary"),
            &[("detail", &error.to_string())],
        );
        let finish = self
            .document
            .edit_mode
            .finish_edit_error(token, error.to_string());
        if finish != BusyFinish::Applied {
            tracing::warn!(?finish, "layer edit error finish did not apply");
        }
        self.scene_ui.status_message = Some(summary.clone());
        let title = self
            .locale
            .tr(crate::i18n::message_id!("repair-edit-failed-title"));
        *self.app_error = Some(AppErrorDialog {
            title,
            summary,
            details: format!(
                "{}\n\n{}\n{layer_label}\n\n{}\n{error:#}",
                self.locale.tr(crate::i18n::message_id!(
                    "repair-edit-failed-details-heading"
                )),
                self.locale
                    .tr(crate::i18n::message_id!("detail-layer-label")),
                self.locale
                    .tr(crate::i18n::message_id!("detail-error-label")),
            ),
            action: AppErrorAction::None,
        });
    }
}

fn commit_layer_edit(commit: LayerEditCommit<'_>) {
    let LayerEditCommit {
        document,
        scene_ui,
        locale,
        app_error,
        token,
        layer_id,
        resolution,
    } = commit;
    let mut finish = LayerEditFinish {
        document,
        scene_ui,
        locale,
        app_error,
    };
    match resolution {
        LayerEditResolution::Applied {
            changed: true,
            status,
        } => finish.applied_changed(token, layer_id, status),
        LayerEditResolution::Applied {
            changed: false,
            status,
        } => finish.applied_unchanged(token, status),
        LayerEditResolution::Failed { error, layer_label } => {
            finish.failed(token, error, layer_label);
        }
    }
}
