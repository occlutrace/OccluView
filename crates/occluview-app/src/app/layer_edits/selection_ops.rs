//! Selection-scoped layer actions: the visible-batch entry point, whole-mesh and
//! component guards, status text, and the face-edit adapter.

use std::path::PathBuf;

use occluview_core::{CoreError, Mesh, Scene, SceneMesh, SceneMeshId};
use occluview_mesh_edit::{
    CoreMeshEditResult, FaceSelection, MeshEditOptions, crop_mesh_to_selected_faces,
    delete_selected_faces_in_mesh, selected_connected_components_in_mesh,
};

use crate::app::SceneContext;
use crate::edit_mode::EditModeController;
use crate::i18n::{LocaleManager, message_id};
use crate::layer_actions::{LayerContextAction, LayerContextApply, LayerContextRequest};
use crate::layers_overlay::layer_label;

use super::cut_separate::MAX_SEPARATE_COMPONENTS;
use super::selection_batch::{
    SelectionBatchOutcome, SelectionBatchRefusal,
    apply_visible_selected_face_mesh_edit_action_with_limit,
};
use super::whole_mesh::{batch_action_label, close_holes_status};
use super::{report_selection_edit_failure, resolve_layer};

/// One requested layer action and the millimeter limit used by its status.
pub(in crate::app) struct SelectionActionOptions {
    /// Action whose outcome the status line describes.
    pub(in crate::app) action: LayerContextAction,
    /// Rim perimeter limit in millimeters shown in the Close Holes status.
    pub(in crate::app) close_holes_limit_mm: Option<f32>,
}

/// Status line for a batch outcome: the refusal, the per-layer Close Holes
/// reports, or the count of changed and removed layers.
pub(in crate::app) fn selection_batch_status(
    outcome: &SelectionBatchOutcome,
    scene: &Scene,
    paths: &[PathBuf],
    options: SelectionActionOptions,
    locale: &LocaleManager,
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
                |(index, layer)| layer_label(paths, layer, index, locale),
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
            SelectionBatchRefusal::TextureBudget(id, parts) => locale.tr_with(
                message_id!("select-texture-budget"),
                &[("layer", &label(*id)), ("parts", &parts.to_string())],
            ),
            SelectionBatchRefusal::HistoryBudget => {
                locale.tr(message_id!("workspace-history-budget"))
            }
            SelectionBatchRefusal::Busy => locale.tr(message_id!("repair-edit-busy")),
            SelectionBatchRefusal::UnconfirmedUnits(id) => locale.tr_with(
                message_id!("repair-units-unconfirmed"),
                &[("layer", &label(*id))],
            ),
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
                close_holes_status(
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
        &[("label", &batch_action_label(action, locale))],
        &[("n", outcome.changed_layers.len() + outcome.removed_layers)],
    )
}

fn scene_layer_ids(scene: &Scene) -> Vec<SceneMeshId> {
    scene.meshes().iter().map(SceneMesh::id).collect()
}

fn mark_spawned_layers_unsaved(
    app: &mut SceneContext<'_>,
    scene: &Scene,
    ids_before: &[SceneMeshId],
) {
    for id in scene.meshes().iter().map(SceneMesh::id) {
        if !ids_before.contains(&id) {
            app.document.mark_mesh_edits_unsaved(id);
        }
    }
}

/// Set the refusal status for a layer request with no visible selection plan.
fn refuse_selection_action_with_status(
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

    // Check the component cap before taking the undo snapshot.
    if request.action == LayerContextAction::SeparateSelectedComponents
        && let Some(parts) = separate_component_overflow(scene, &request, &app.document.edit_mode)
    {
        app.scene_ui.status_message = Some(app.ui.locale.tr_with(
            message_id!("select-splits"),
            &[("parts", &parts.to_string()), ("layer", &layer_label)],
        ));
        return LayerContextApply::default();
    }

    let has_selection = app
        .document
        .edit_mode
        .selected_faces_for_layer(request.layer_id)
        .is_some_and(|selection| selection.selected_count() > 0);
    app.scene_ui.status_message = Some(if has_selection {
        app.ui
            .locale
            .tr_with(message_id!("edit-no-changes"), &[("layer", &layer_label)])
    } else {
        app.ui.locale.tr(message_id!("edit-select-faces-first"))
    });
    LayerContextApply::default()
}

fn request_layer<'a>(scene: &'a Scene, request: &LayerContextRequest) -> Option<&'a SceneMesh> {
    scene
        .meshes()
        .get(request.index)
        .filter(|entry| entry.id() == request.layer_id)
}

/// Apply a context-menu action to every visible layer with marked faces; with no
/// visible plan, set the single-layer status.
pub(super) fn apply_visible_selection_batch_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
    request: LayerContextRequest,
) -> LayerContextApply {
    if request_layer(scene, &request).is_none() {
        return LayerContextApply::default();
    }
    let plan = app.document.edit_mode.visible_selection_plan(scene);
    if plan.is_empty() {
        return refuse_selection_action_with_status(app, scene, paths, request);
    }
    let ids_before = scene_layer_ids(scene);
    let action = request.action;
    let options = SelectionActionOptions {
        action,
        close_holes_limit_mm: None,
    };
    match apply_visible_selected_face_mesh_edit_action_with_limit(
        scene,
        &mut app.document.edit_mode,
        action,
        None,
    ) {
        Ok(outcome) => {
            let apply = if outcome.apply.scene_changed {
                for layer_id in &outcome.changed_layers {
                    app.document.mark_mesh_edits_unsaved(*layer_id);
                }
                mark_spawned_layers_unsaved(app, scene, &ids_before);
                outcome.apply
            } else {
                LayerContextApply::default()
            };
            app.scene_ui.status_message = Some(selection_batch_status(
                &outcome,
                scene,
                paths,
                options,
                &app.ui.locale,
            ));
            apply
        }
        Err(error) => {
            report_selection_edit_failure(
                &app.ui.locale,
                app.scene_ui,
                &mut app.ui.app_error,
                &error,
            );
            LayerContextApply::default()
        }
    }
}

/// Dispatch Delete or Crop on the face selection; any other action logs an error and fails.
pub(super) fn run_face_edit(
    mesh: &Mesh,
    selection: &FaceSelection,
    action: LayerContextAction,
) -> Result<CoreMeshEditResult, CoreError> {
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
        // Only face-edit actions reach this adapter; report anything else as a failed edit.
        other => {
            tracing::error!(?other, "non-face-edit action routed to face-edit adapter");
            Err(CoreError::Geometry(format!(
                "internal: {other:?} is not a face edit"
            )))
        }
    }
}

fn separate_component_overflow(
    scene: &Scene,
    request: &LayerContextRequest,
    edit_mode: &EditModeController,
) -> Option<usize> {
    if request.action != LayerContextAction::SeparateSelectedComponents {
        return None;
    }
    let entry = request_layer(scene, request)?;
    let selection = edit_mode.selected_faces_for_layer(request.layer_id)?;
    let components = selected_connected_components_in_mesh(&entry.mesh, &selection).ok()?;
    (components.len() > MAX_SEPARATE_COMPONENTS).then_some(components.len())
}

fn selection_covers_whole_mesh(
    scene: &Scene,
    request: &LayerContextRequest,
    edit_mode: &EditModeController,
) -> bool {
    let Some(entry) = request_layer(scene, request) else {
        return false;
    };
    let total = entry.mesh.triangle_count();
    total > 0
        && edit_mode
            .selected_faces_for_layer(request.layer_id)
            .is_some_and(|selection| selection.selected_count() == total)
}
