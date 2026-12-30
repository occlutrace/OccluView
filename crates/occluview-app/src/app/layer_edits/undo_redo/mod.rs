//! Undo/redo orchestration: structural scene history first, then single-layer mesh history.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use occluview_core::{Scene, SceneMesh, SceneMeshId};

use crate::app::SceneContext;
use crate::app::state_document::DocumentState;
use crate::edit_mode::{EditModeController, StructuralHistoryStep};
use crate::i18n::{MessageId, message_id};
use crate::layer_actions::{LayerContextAction, LayerContextApply, LayerContextRequest};
use crate::layers_overlay;

use super::{resolve_layer, structural_apply};

/// Undo the last edit for the history layer and set the status text.
pub(in crate::app) fn apply_last_mesh_edit_undo_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
) -> LayerContextApply {
    let Some(layer_id) = app.document.edit_mode.undo_layer_id() else {
        app.scene_ui.status_message = Some(app.ui.locale.tr(message_id!("undo-nothing")));
        return LayerContextApply::default();
    };
    let Some(index) = history_layer_index(app, scene, layer_id, message_id!("undo-nothing")) else {
        return LayerContextApply::default();
    };
    apply_layer_undo_with_status(
        app,
        scene,
        paths,
        LayerContextRequest {
            index,
            layer_id,
            action: LayerContextAction::UndoLastMeshEdit,
        },
    )
}

/// Re-apply the last undone mesh edit (Ctrl+Y / Ctrl+Shift+Z).
pub(in crate::app) fn apply_last_mesh_edit_redo_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
) -> LayerContextApply {
    let Some(layer_id) = app.document.edit_mode.redo_layer_id() else {
        app.scene_ui.status_message = Some(app.ui.locale.tr(message_id!("redo-nothing")));
        return LayerContextApply::default();
    };
    let Some(index) = history_layer_index(app, scene, layer_id, message_id!("redo-nothing")) else {
        return LayerContextApply::default();
    };
    let Some(current) = scene.meshes().get(index).cloned() else {
        return LayerContextApply::default();
    };
    let layer_label = layers_overlay::layer_label(paths, &current, index, &app.ui.locale);
    let redid_status = app
        .ui
        .locale
        .tr_with(message_id!("redo-redid"), &[("layer", &layer_label)]);

    match app.document.edit_mode.redo_last_scene_edit(scene, layer_id) {
        StructuralHistoryStep::Restored(restored_scene) => {
            return install_restored_scene(app, scene, restored_scene, redid_status);
        }
        StructuralHistoryStep::SceneChanged => {
            app.scene_ui.status_message = Some(
                app.ui
                    .locale
                    .tr_with(message_id!("redo-unavailable"), &[("layer", &layer_label)]),
            );
            return LayerContextApply::default();
        }
        StructuralHistoryStep::NotAvailable => {}
    }
    let Some(restored) = app.document.edit_mode.redo_last_layer_edit(&current) else {
        return LayerContextApply::default();
    };
    if !install_restored_layer_mesh(scene, index, restored) {
        return LayerContextApply::default();
    }
    app.document.mark_mesh_edits_unsaved(layer_id);
    app.scene_ui.status_message = Some(redid_status);
    structural_apply()
}

fn history_layer_index(
    app: &mut SceneContext<'_>,
    scene: &Scene,
    layer_id: SceneMeshId,
    missing: MessageId,
) -> Option<usize> {
    let Some(index) = scene
        .meshes()
        .iter()
        .position(|entry| entry.id() == layer_id)
    else {
        app.scene_ui.status_message = Some(app.ui.locale.tr(missing));
        return None;
    };
    Some(index)
}

fn mark_restored_scene_unsaved(document: &mut DocumentState, current: &Scene, restored: &Scene) {
    let restored_ids: BTreeSet<_> = restored.meshes().iter().map(SceneMesh::id).collect();
    document
        .unsaved_edit_layer_ids
        .retain(|id| restored_ids.contains(id));
    let previous = current
        .meshes()
        .iter()
        .map(|entry| (entry.id(), entry))
        .collect::<BTreeMap<_, _>>();
    for entry in restored.meshes() {
        if previous.get(&entry.id()).is_none_or(|before| {
            !Arc::ptr_eq(&before.mesh, &entry.mesh)
                || before.transform != entry.transform
                || before.import_units() != entry.import_units()
        }) {
            document.mark_mesh_edits_unsaved(entry.id());
        }
    }
}

/// Installs a restored scene, marks its changed layers unsaved, and shows `status`.
/// The status text is built before the restore because the restored scene may not hold the layer.
fn install_restored_scene(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    restored: Scene,
    status: String,
) -> LayerContextApply {
    mark_restored_scene_unsaved(app.document, scene, &restored);
    *scene = restored;
    app.scene_ui.status_message = Some(status);
    structural_apply()
}

/// Undo one layer request and set the status text and unsaved layers.
pub(super) fn apply_layer_undo_with_status(
    app: &mut SceneContext<'_>,
    scene: &mut Scene,
    paths: &[PathBuf],
    request: LayerContextRequest,
) -> LayerContextApply {
    if request.action != LayerContextAction::UndoLastMeshEdit {
        return LayerContextApply::default();
    }
    let Some((_, layer_label)) = resolve_layer(scene, paths, &request, &app.ui.locale) else {
        return LayerContextApply::default();
    };
    let undid_status = app
        .ui
        .locale
        .tr_with(message_id!("undo-undid"), &[("layer", &layer_label)]);
    // Structural undo refuses when the scene changed since the snapshot.
    match app
        .document
        .edit_mode
        .undo_last_scene_edit(scene, request.layer_id)
    {
        StructuralHistoryStep::Restored(restored) => {
            return install_restored_scene(app, scene, restored, undid_status);
        }
        StructuralHistoryStep::SceneChanged => {
            app.scene_ui.status_message = Some(
                app.ui
                    .locale
                    .tr_with(message_id!("undo-unavailable"), &[("layer", &layer_label)]),
            );
            return LayerContextApply::default();
        }
        StructuralHistoryStep::NotAvailable => {}
    }
    let apply = apply_layer_undo(scene, request, &mut app.document.edit_mode);
    if apply.scene_changed {
        app.document.mark_mesh_edits_unsaved(request.layer_id);
        app.scene_ui.status_message = Some(undid_status);
    }
    apply
}

/// Undo the request's structural or single-layer step without status or unsaved marking.
pub(super) fn apply_layer_undo(
    scene: &mut Scene,
    request: LayerContextRequest,
    edit_mode: &mut EditModeController,
) -> LayerContextApply {
    let LayerContextRequest {
        index,
        layer_id,
        action,
    } = request;
    if action != LayerContextAction::UndoLastMeshEdit {
        return LayerContextApply::default();
    }
    let Some(current) = scene.meshes().get(index).cloned() else {
        return LayerContextApply::default();
    };
    if current.id() != layer_id {
        return LayerContextApply::default();
    }
    match edit_mode.undo_last_scene_edit(scene, layer_id) {
        StructuralHistoryStep::Restored(restored_scene) => {
            *scene = restored_scene;
            return structural_apply();
        }
        StructuralHistoryStep::SceneChanged => return LayerContextApply::default(),
        StructuralHistoryStep::NotAvailable => {}
    }
    let Some(restored) = edit_mode.undo_last_layer_edit(&current) else {
        return LayerContextApply::default();
    };
    if !install_restored_layer_mesh(scene, index, restored) {
        return LayerContextApply::default();
    }
    structural_apply()
}

fn install_restored_layer_mesh(scene: &mut Scene, index: usize, restored: SceneMesh) -> bool {
    let Some(entry) = scene.meshes_mut().get_mut(index) else {
        return false;
    };
    if entry.id() != restored.id() {
        return false;
    }
    let replacement = entry.with_mesh(restored.mesh);
    *entry = replacement;
    // Warm the cached bbox so the next scene bounds query does not walk the vertices;
    // the value is unused.
    let _cached_bbox = entry.mesh.bbox();
    true
}

#[cfg(test)]
mod tests;
