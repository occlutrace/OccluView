//! Selection-scoped ops (Delete / Crop and the Cut / Separate entry): guards
//! for empty and whole-mesh selections, then routing to the executors.

use super::super::{
    AppErrorAction, AppErrorDialog, EditModeController, LayerContextAction, LayerContextApply,
    LayerContextRequest, PathBuf, Scene, SceneContext,
};
use super::selection_batch::{
    apply_visible_selected_face_mesh_edit_action_with_limit, SelectionBatchOutcome,
    SelectionBatchRefusal,
};
use super::cut_separate::{
    apply_cut_selection_to_new_layer, apply_separate_selected_components, structural_apply,
    MAX_SEPARATE_COMPONENTS,
};
use super::whole_mesh::{edit_command_for_layer_action, layer_edit_status};
use super::{resolve_layer, with_undoable_note, SelectedFaceEditContext};
use crate::i18n::message_id;
use occluview_core::{CoreError, SceneMeshId};
use occluview_mesh_edit::{
    crop_mesh_to_selected_faces, delete_selected_faces_in_mesh,
    selected_connected_components_in_mesh, MeshEditOptions,
};
use std::sync::Arc;

pub(crate) struct SelectionActionOptions {
    pub(crate) action: LayerContextAction,
    pub(crate) close_holes_limit_mm: Option<f32>,
}

pub(crate) fn selection_batch_status(
    outcome: &SelectionBatchOutcome,
    scene: &Scene,
    paths: &[PathBuf],
    options: SelectionActionOptions,
    locale: &crate::i18n::LocaleManager,
) -> String {
    let SelectionActionOptions {
        action,
        close_holes_limit_mm: limit,
    } = options;
    let label = |id| {
        scene
            .meshes()
            .iter()
            .enumerate()
            .find(|(_, layer)| layer.id() == id)
            .map_or_else(
                || locale.tr(message_id!("batch-edited")),
                |(index, layer)| crate::layers_overlay::layer_label(paths, layer, index, locale),
            )
    };
    if let Some(reason) = &outcome.refusal {
        return match reason {
            SelectionBatchRefusal::WholeSelection(id) => locale.tr_with(
                if action == LayerContextAction::CropToSelectedFaces {
                    message_id!("select-covers-all")
                } else {
                    message_id!("select-covers-remove")
                },
                &[("layer", &label(*id))],
            ),
            SelectionBatchRefusal::TooManyComponents(id, parts) => locale.tr_with(
                message_id!("select-splits"),
                &[("layer", &label(*id)), ("parts", &parts.to_string())],
            ),
            SelectionBatchRefusal::HistoryBudget => {
                locale.tr(message_id!("workspace-history-budget"))
            }
            SelectionBatchRefusal::Busy => locale.tr(message_id!("repair-edit-busy")),
            SelectionBatchRefusal::NoSelection | SelectionBatchRefusal::StaleSelection => {
                locale.tr(message_id!("edit-select-faces-first"))
            }
        };
    }
    if !outcome.holes.is_empty() {
        return outcome
            .holes
            .iter()
            .map(|(id, report)| {
                super::whole_mesh::close_holes_status(
                    &label(*id),
                    Some(report),
                    limit,
                    outcome.changed_layers.contains(id),
                    locale,
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
    }
    locale.tr_plural(
        message_id!("batchedit-status"),
        &[(
            "label",
            &super::whole_mesh::batch_action_label(action, locale),
        )],
        &[("n", outcome.changed_layers.len() + outcome.removed_layers)],
    )
}

pub(super) fn apply_selection_action_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
    request: LayerContextRequest,
) -> LayerContextApply {
    let layer_label = resolve_layer(scene, paths, &request, &app.ui.locale).map_or_else(
        || {
            app.ui.locale.tr_with(
                message_id!("layer-unnamed"),
                &[("n", &(request.index + 1).to_string())],
            )
        },
        |(_, label)| label,
    );

    if selection_covers_whole_mesh(scene, &request, &app.document.edit_mode) {
        app.scene_ui.status_message = Some(match request.action {
            LayerContextAction::CropToSelectedFaces => app
                .ui
                .locale
                .tr_with(message_id!("select-covers-all"), &[("layer", &layer_label)]),
            _ => app.ui.locale.tr_with(
                message_id!("select-covers-remove"),
                &[("layer", &layer_label)],
            ),
        });
        return LayerContextApply::default();
    }

    // Refuse an oversized Separate before the undo snapshot is taken.
    if request.action == LayerContextAction::SeparateSelectedComponents {
        if let Some(parts) = separate_component_overflow(scene, &request, &app.document.edit_mode) {
            app.scene_ui.status_message = Some(app.ui.locale.tr_with(
                message_id!("select-splits"),
                &[("parts", &parts.to_string()), ("layer", &layer_label)],
            ));
            return LayerContextApply::default();
        }
    }

    // Spawned layers have no file yet; snapshot pre-op ids to mark them unsaved.
    let ids_before: Vec<_> = scene
        .meshes()
        .iter()
        .map(occluview_core::SceneMesh::id)
        .collect();
    match apply_selection_action(scene, request, &mut app.document.edit_mode) {
        Ok(apply) => {
            if apply.scene_changed {
                app.document.mark_mesh_edits_unsaved(request.layer_id);
                if apply.structural_scene_change {
                    let spawned: Vec<_> = scene
                        .meshes()
                        .iter()
                        .map(occluview_core::SceneMesh::id)
                        .filter(|id| !ids_before.contains(id))
                        .collect();
                    for id in spawned {
                        app.document.mark_mesh_edits_unsaved(id);
                    }
                }
                let status = layer_edit_status(&layer_label, request.action, &app.ui.locale);
                app.scene_ui.status_message = Some(with_undoable_note(
                    &app.document.edit_mode,
                    &app.ui.locale,
                    status,
                ));
            } else {
                let has_selection = app
                    .document
                    .edit_mode
                    .selected_faces_for_layer(request.layer_id)
                    .is_some_and(|selection| selection.selected_count() > 0);
                app.scene_ui.status_message = Some(
                    if let Some(parts) =
                        separate_component_overflow(scene, &request, &app.document.edit_mode)
                    {
                        app.ui.locale.tr_with(
                            message_id!("select-splits"),
                            &[("parts", &parts.to_string()), ("layer", &layer_label)],
                        )
                    } else if has_selection {
                        app.ui
                            .locale
                            .tr_with(message_id!("edit-no-changes"), &[("layer", &layer_label)])
                    } else {
                        app.ui.locale.tr(message_id!("edit-select-faces-first"))
                    },
                );
            }
            apply
        }
        Err(error) => {
            let summary = app.ui.locale.tr_with(
                message_id!("edit-apply-failed-summary"),
                &[("detail", &error.to_string())],
            );
            app.scene_ui.status_message = Some(summary.clone());
            app.ui.app_error = Some(AppErrorDialog {
                title: app.ui.locale.tr(message_id!("edit-apply-failed-title")),
                summary,
                details: format!(
                    "Selection edit failed\n\nLayer:\n{layer_label}\n\nError:\n{error:#}"
                ),
                action: AppErrorAction::None,
            });
            LayerContextApply::default()
        }
    }
}

/// Run a context-menu action on the layers the operator marked and are visible.
/// Falls back to the single-layer path when no visible selection exists.
pub(super) fn apply_visible_selection_batch_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
    request: LayerContextRequest,
) -> LayerContextApply {
    if scene
        .meshes()
        .get(request.index)
        .is_none_or(|entry| entry.id() != request.layer_id)
    {
        return LayerContextApply::default();
    }
    let plan = app.document.edit_mode.visible_selection_plan(scene);
    if plan.is_empty() {
        // No visible marks: fall back to the single-layer path so refusal copy stays exact.
        return apply_selection_action_with_status(app, scene, paths, request);
    }
    let ids_before: Vec<SceneMeshId> = scene
        .meshes()
        .iter()
        .map(occluview_core::SceneMesh::id)
        .collect();
    let action = request.action;
    match apply_visible_selected_face_mesh_edit_action_with_limit(
        scene,
        &mut app.document.edit_mode,
        action,
        None,
    ) {
        Ok(outcome) if outcome.apply.scene_changed => {
            let apply = outcome.apply;
            for layer_id in &outcome.changed_layers {
                app.document.mark_mesh_edits_unsaved(*layer_id);
            }
            for id in scene
                .meshes()
                .iter()
                .map(occluview_core::SceneMesh::id)
                .filter(|id| !ids_before.contains(id))
            {
                app.document.mark_mesh_edits_unsaved(id);
            }
            app.scene_ui.status_message = Some(selection_batch_status(
                &outcome,
                scene,
                paths,
                SelectionActionOptions {
                    action,
                    close_holes_limit_mm: None,
                },
                &app.ui.locale,
            ));
            apply
        }
        Ok(outcome) => {
            app.scene_ui.status_message = Some(selection_batch_status(
                &outcome,
                scene,
                paths,
                SelectionActionOptions {
                    action,
                    close_holes_limit_mm: None,
                },
                &app.ui.locale,
            ));
            LayerContextApply::default()
        }
        Err(error) => {
            let summary = app.ui.locale.tr_with(
                message_id!("edit-apply-failed-summary"),
                &[("detail", &error.to_string())],
            );
            app.scene_ui.status_message = Some(summary.clone());
            app.ui.app_error = Some(AppErrorDialog {
                title: app.ui.locale.tr(message_id!("edit-apply-failed-title")),
                summary,
                details: format!("Multi-layer selection edit failed\n\nError:\n{error:#}"),
                action: AppErrorAction::None,
            });
            LayerContextApply::default()
        }
    }
}

pub(super) fn apply_selection_action(
    scene: &mut Scene,
    request: LayerContextRequest,
    edit_mode: &mut EditModeController,
) -> Result<LayerContextApply, CoreError> {
    let LayerContextRequest {
        index,
        layer_id,
        action,
    } = request;
    if !matches!(
        action,
        LayerContextAction::DeleteSelectedFaces
            | LayerContextAction::CropToSelectedFaces
            | LayerContextAction::CutSelectionToNewLayer
            | LayerContextAction::SeparateSelectedComponents
    ) {
        return Ok(LayerContextApply::default());
    }
    let Some(entry) = scene.meshes().get(index) else {
        return Ok(LayerContextApply::default());
    };
    if entry.id() != layer_id {
        return Ok(LayerContextApply::default());
    }
    let Some(selection) = edit_mode
        .visible_selection_plan(scene)
        .into_iter()
        .find(|selection| selection.layer_id == layer_id)
        .map(|selection| selection.selection)
    else {
        return Ok(LayerContextApply::default());
    };
    if selection.selected_count() == 0 {
        return Ok(LayerContextApply::default());
    }
    // A whole-mesh selection would leave an empty layer (delete/cut/separate) or change nothing (crop).
    if selection_covers_whole_mesh(scene, &request, edit_mode) {
        return Ok(LayerContextApply::default());
    }
    let Some(command) = edit_command_for_layer_action(action) else {
        return Ok(LayerContextApply::default());
    };
    let token = if matches!(
        action,
        LayerContextAction::CutSelectionToNewLayer | LayerContextAction::SeparateSelectedComponents
    ) {
        edit_mode.begin_scene_edit(scene, layer_id, command)
    } else {
        edit_mode.begin_layer_edit(entry, command)
    };
    let Some(token) = token else {
        return Ok(LayerContextApply::default());
    };

    match action {
        LayerContextAction::DeleteSelectedFaces | LayerContextAction::CropToSelectedFaces => {
            apply_single_layer_selected_face_edit(
                scene,
                SelectedFaceEditContext {
                    index,
                    layer_id,
                    token,
                },
                action,
                &selection,
                edit_mode,
            )
        }
        LayerContextAction::CutSelectionToNewLayer => apply_cut_selection_to_new_layer(
            scene,
            SelectedFaceEditContext {
                index,
                layer_id,
                token,
            },
            &selection,
            edit_mode,
        ),
        LayerContextAction::SeparateSelectedComponents => apply_separate_selected_components(
            scene,
            SelectedFaceEditContext {
                index,
                layer_id,
                token,
            },
            &selection,
            edit_mode,
        ),
        _ => Ok(LayerContextApply::default()),
    }
}

fn apply_single_layer_selected_face_edit(
    scene: &mut Scene,
    context: SelectedFaceEditContext,
    action: LayerContextAction,
    selection: &occluview_mesh_edit::FaceSelection,
    edit_mode: &mut EditModeController,
) -> Result<LayerContextApply, CoreError> {
    let Some(entry) = scene.meshes_mut().get_mut(context.index) else {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    };
    if entry.id() != context.layer_id {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    }

    let edited = run_face_edit(&entry.mesh, selection, action);
    let edited = match edited {
        Ok(edited) => edited,
        Err(error) => {
            let _ = edit_mode.finish_layer_edit_error(context.token, error.to_string());
            return Err(error);
        }
    };

    // Callers guarantee a non-empty, non-whole-mesh selection, so this write is a real change.
    entry.mesh = Arc::new(edited.mesh);
    let _ = edit_mode.finish_layer_edit_success(context.token);
    Ok(structural_apply())
}

pub(super) fn run_face_edit(
    mesh: &occluview_core::Mesh,
    selection: &occluview_mesh_edit::FaceSelection,
    action: LayerContextAction,
) -> Result<occluview_mesh_edit::CoreMeshEditResult, CoreError> {
    match action {
        LayerContextAction::DeleteSelectedFaces => delete_selected_faces_in_mesh(
            mesh,
            selection,
            MeshEditOptions {
                compact_vertices: true,
                ..MeshEditOptions::default()
            },
        ),
        LayerContextAction::CropToSelectedFaces => crop_mesh_to_selected_faces(
            mesh,
            selection,
            MeshEditOptions {
                compact_vertices: true,
                ..MeshEditOptions::default()
            },
        ),
        // Only the two face-edit actions reach this adapter; anything else is an internal routing error.
        // Report it as a failed edit instead of panicking.
        other => {
            tracing::error!(?other, "non-face-edit action routed to face-edit adapter");
            Err(CoreError::Geometry(format!(
                "internal: {other:?} is not a face edit"
            )))
        }
    }
}

/// Number of connected components to report when Separate is refused for exceeding
/// MAX_SEPARATE_COMPONENTS; None for other actions or when within the cap.
fn separate_component_overflow(
    scene: &Scene,
    request: &LayerContextRequest,
    edit_mode: &EditModeController,
) -> Option<usize> {
    if request.action != LayerContextAction::SeparateSelectedComponents {
        return None;
    }
    let entry = scene
        .meshes()
        .get(request.index)
        .filter(|entry| entry.id() == request.layer_id)?;
    let selection = edit_mode.selected_faces_for_layer(request.layer_id)?;
    let components = selected_connected_components_in_mesh(&entry.mesh, &selection).ok()?;
    (components.len() > MAX_SEPARATE_COMPONENTS).then_some(components.len())
}

fn selection_covers_whole_mesh(
    scene: &Scene,
    request: &LayerContextRequest,
    edit_mode: &EditModeController,
) -> bool {
    let Some(entry) = scene
        .meshes()
        .get(request.index)
        .filter(|entry| entry.id() == request.layer_id)
    else {
        return false;
    };
    let total = entry.mesh.triangle_count();
    total > 0
        && edit_mode
            .selected_faces_for_layer(request.layer_id)
            .is_some_and(|selection| selection.selected_count() == total)
}
