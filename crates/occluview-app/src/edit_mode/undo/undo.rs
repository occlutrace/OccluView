use occluview_core::{Scene, SceneMesh, SceneMeshId};

use crate::app::workspace::history::{HistoryDirection, HistorySnapshot, HistoryStepKind};

use super::super::state::{EditModeState, LayerKey};
use super::super::EditModeController;
use super::snapshot::{
    layer_snapshot_bytes, scene_layer_ids, scene_matches_guard, scene_snapshot_bytes,
    MeshEditUndoSnapshot,
};

/// Outcome of attempting a structural (whole-scene) undo or redo step.
pub(crate) enum StructuralHistoryStep {
    /// No structural step is available in this direction.
    NotAvailable,
    /// The live scene gained or lost layers since the snapshot; a restore would lose or revive one.
    SceneChanged,
    /// The scene to swap into the viewport.
    Restored(Scene),
}

impl EditModeController {
    /// Whether the most recent `begin_*_edit` stored its pre-op snapshot.
    pub(crate) fn last_edit_undoable(&self) -> bool {
        self.last_snapshot_stored
    }

    pub(crate) fn undo_layer_id(&self) -> Option<SceneMeshId> {
        let step = self
            .history
            .borrow()
            .top_step(self.history_scope, HistoryDirection::Undo)?;
        match step.kind {
            HistoryStepKind::LayerEdit { layer_id } | HistoryStepKind::SceneEdit { layer_id } => {
                Some(layer_id)
            }
            HistoryStepKind::Transfer => None,
        }
    }

    pub(crate) fn redo_layer_id(&self) -> Option<SceneMeshId> {
        let step = self
            .history
            .borrow()
            .top_step(self.history_scope, HistoryDirection::Redo)?;
        match step.kind {
            HistoryStepKind::LayerEdit { layer_id } | HistoryStepKind::SceneEdit { layer_id } => {
                Some(layer_id)
            }
            HistoryStepKind::Transfer => None,
        }
    }

    /// Re-apply the last undone layer edit (Ctrl+Y).
    pub(crate) fn redo_last_layer_edit(&mut self, current: &SceneMesh) -> Option<SceneMesh> {
        self.apply_layer_step(current, HistoryDirection::Redo)
    }

    /// Re-apply the last undone structural (whole-scene) edit.
    pub(crate) fn redo_last_scene_edit(
        &mut self,
        current: &Scene,
        layer_id: SceneMeshId,
    ) -> StructuralHistoryStep {
        self.apply_scene_step(current, layer_id, HistoryDirection::Redo)
    }

    pub(crate) fn undo_last_layer_edit(&mut self, current: &SceneMesh) -> Option<SceneMesh> {
        self.apply_layer_step(current, HistoryDirection::Undo)
    }

    pub(crate) fn undo_last_scene_edit(
        &mut self,
        current: &Scene,
        layer_id: SceneMeshId,
    ) -> StructuralHistoryStep {
        self.apply_scene_step(current, layer_id, HistoryDirection::Undo)
    }

    /// Undo or redo a single-layer snapshot; `None` if the layer or step does not match.
    fn apply_layer_step(
        &mut self,
        current: &SceneMesh,
        direction: HistoryDirection,
    ) -> Option<SceneMesh> {
        if matches!(self.state, EditModeState::Busy { .. }) {
            return None;
        }
        let step = self
            .history
            .borrow()
            .top_step(self.history_scope, direction)?;
        if step.kind
            != (HistoryStepKind::LayerEdit {
                layer_id: current.id(),
            })
        {
            return None;
        }
        if !matches!(
            self.history
                .borrow()
                .payload::<MeshEditUndoSnapshot>(step.command_id),
            Some(MeshEditUndoSnapshot::Layer(_))
        ) {
            return None;
        }
        let restored = match self.history.borrow_mut().navigate_edit(
            self.history_scope,
            direction,
            step.command_id,
            HistorySnapshot {
                value: MeshEditUndoSnapshot::Layer(current.clone()),
                bytes: layer_snapshot_bytes(current),
            },
        )? {
            MeshEditUndoSnapshot::Layer(restored) => restored,
            MeshEditUndoSnapshot::Scene { .. } => return None,
        };
        self.state = EditModeState::ActiveDirty {
            layer: LayerKey::from_scene_mesh_id(restored.id()),
        };
        Some(restored)
    }

    /// Undo or redo a whole-scene snapshot, refusing a restore when layer ids differ from the guard.
    fn apply_scene_step(
        &mut self,
        current: &Scene,
        layer_id: SceneMeshId,
        direction: HistoryDirection,
    ) -> StructuralHistoryStep {
        if matches!(self.state, EditModeState::Busy { .. }) {
            return StructuralHistoryStep::NotAvailable;
        }
        let Some(step) = self
            .history
            .borrow()
            .top_step(self.history_scope, direction)
        else {
            return StructuralHistoryStep::NotAvailable;
        };
        if step.kind != (HistoryStepKind::SceneEdit { layer_id }) {
            return StructuralHistoryStep::NotAvailable;
        }
        // The step must be a scene snapshot whose guard still matches the live
        // scene; the reverse step guards the scene being restored.
        let reverse_guard = {
            let history = self.history.borrow();
            let Some(MeshEditUndoSnapshot::Scene {
                scene: restore_scene,
                guard_ids,
                ..
            }) = history.payload::<MeshEditUndoSnapshot>(step.command_id)
            else {
                return StructuralHistoryStep::NotAvailable;
            };
            if !scene_matches_guard(current, guard_ids) {
                return StructuralHistoryStep::SceneChanged;
            }
            scene_layer_ids(restore_scene)
        };
        let restored = match self.history.borrow_mut().navigate_edit(
            self.history_scope,
            direction,
            step.command_id,
            HistorySnapshot {
                value: MeshEditUndoSnapshot::Scene {
                    scene: current.clone(),
                    guard_ids: reverse_guard,
                },
                bytes: scene_snapshot_bytes(current),
            },
        ) {
            Some(MeshEditUndoSnapshot::Scene { scene, .. }) => scene,
            Some(MeshEditUndoSnapshot::Layer(_)) | None => {
                return StructuralHistoryStep::NotAvailable;
            }
        };
        self.state = EditModeState::ActiveDirty {
            layer: LayerKey::from_scene_mesh_id(layer_id),
        };
        StructuralHistoryStep::Restored(restored)
    }
}
