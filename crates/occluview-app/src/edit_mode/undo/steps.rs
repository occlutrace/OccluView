//! Structural history steps that undo and redo edit-mode layer or scene snapshots.

use std::sync::Arc;

use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId};

use crate::app::workspace::history::{HistoryDirection, HistorySnapshot, HistoryStepKind};

use super::super::EditModeController;
use super::super::state::{EditModeState, LayerKey};
use super::snapshot::{
    MeshEditUndoSnapshot, layer_snapshot_bytes, scene_layer_ids, scene_matches_guard,
    scene_snapshot_bytes,
};

pub(crate) enum StructuralHistoryStep {
    NotAvailable,
    SceneChanged,
    Restored(Scene),
}

impl EditModeController {
    pub(crate) fn last_edit_undoable(&self) -> bool {
        self.last_snapshot_stored
    }

    pub(crate) fn undo_layer_id(&self) -> Option<SceneMeshId> {
        self.top_layer_id(HistoryDirection::Undo)
    }

    pub(crate) fn redo_layer_id(&self) -> Option<SceneMeshId> {
        self.top_layer_id(HistoryDirection::Redo)
    }

    fn top_layer_id(&self, direction: HistoryDirection) -> Option<SceneMeshId> {
        let step = self
            .history
            .borrow()
            .top_step(self.history_scope, direction)?;
        match step.kind {
            HistoryStepKind::LayerEdit { layer_id } | HistoryStepKind::SceneEdit { layer_id } => {
                Some(layer_id)
            }
            HistoryStepKind::Transfer => None,
        }
    }

    pub(crate) fn redo_last_layer_edit(&mut self, current: &SceneMesh) -> Option<SceneMesh> {
        self.apply_layer_step(current, HistoryDirection::Redo)
    }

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
        // Check the variant before navigate_edit swaps the payload and moves the cursor.
        let (restored, reverse) = match self
            .history
            .borrow()
            .payload::<MeshEditUndoSnapshot>(step.command_id)?
        {
            MeshEditUndoSnapshot::Layer(snapshot) => (
                snapshot.clone(),
                HistorySnapshot {
                    value: MeshEditUndoSnapshot::Layer(current.clone()),
                    bytes: layer_snapshot_bytes(current),
                },
            ),
            MeshEditUndoSnapshot::LayerDelta { shell, delta } => {
                let Some((mesh, back)) = delta.apply(&current.mesh) else {
                    tracing::warn!("an undo step does not fit the mesh of its layer");
                    return None;
                };
                // The next pick on the restored mesh must not build its tree on the frame thread.
                let mesh = Arc::new(mesh);
                let warm = Arc::clone(&mesh);
                std::thread::spawn(move || warm.warm_bvh());
                let bytes = back.bytes();
                (
                    shell.with_mesh(mesh),
                    HistorySnapshot {
                        value: MeshEditUndoSnapshot::LayerDelta {
                            shell: current.with_mesh(Arc::new(Mesh::empty())),
                            delta: Box::new(back),
                        },
                        bytes,
                    },
                )
            }
            MeshEditUndoSnapshot::Scene { .. } => return None,
        };
        self.history.borrow_mut().navigate_edit(
            self.history_scope,
            direction,
            step.command_id,
            reverse,
        )?;
        self.state = EditModeState::ActiveDirty {
            layer: LayerKey::from_scene_mesh_id(restored.id()),
        };
        Some(restored)
    }

    /// Restore the layers of a structural step. A layer that is still in `current` keeps its
    /// live tint, opacity and display toggles: they are not part of a mesh edit.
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
        // The guard must still match the live scene; the reverse step guards the restore.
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
        let mut restored = match self.history.borrow_mut().navigate_edit(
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
            Some(MeshEditUndoSnapshot::Layer(_) | MeshEditUndoSnapshot::LayerDelta { .. })
            | None => {
                return StructuralHistoryStep::NotAvailable;
            }
        };
        for entry in restored.meshes_mut() {
            if let Some(live) = current.meshes().iter().find(|live| live.id() == entry.id()) {
                *entry = entry.clone().with_look_of(live);
            }
        }
        self.state = EditModeState::ActiveDirty {
            layer: LayerKey::from_scene_mesh_id(layer_id),
        };
        StructuralHistoryStep::Restored(restored)
    }
}
