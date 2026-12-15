//! Document-owned scene state: scene, selection, unsaved tracking, load bookkeeping.
//! `scene` is the only content handle; `edit_mode` owns undo and redo.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui;
use occluview_core::{OverlayKind, Scene, SceneMeshId};

use crate::edit_mode::EditModeController;
use crate::scene_loading::{replace_result_requires_guard, LoadQueueCameraReset};

/// Per-scene document state: live scene, paths, unsaved markers, and load bookkeeping.
pub(super) struct DocumentState {
    pub(super) scene: Option<Arc<Scene>>,
    pub(super) current_paths: Vec<PathBuf>,
    pub(super) departed_layer_paths: HashMap<SceneMeshId, PathBuf>,
    pub(super) focused_layer_id: Option<SceneMeshId>,
    edit_metadata: Option<EditMetadata>,
    /// Bumped when committed scene content or unsaved mesh edits change.
    pub(super) content_revision: u64,
    pub(super) edit_mode: EditModeController,
    pub(super) unsaved_edit_layer_ids: BTreeSet<SceneMeshId>,
    pub(super) hidden_layer_stack: Vec<SceneMeshId>,
    pub(super) translucent_layer_restore: HashMap<SceneMeshId, f32>,
    pub(super) mesh_selection_drag: Option<MeshSelectionDrag>,
    pub(super) load_queue_camera_reset: LoadQueueCameraReset,
    pub(super) camera_modified_during_load: bool,
    pub(super) unsaved_drag_pose: bool,
    pub(super) unsaved_sculpt_stroke: bool,
}

struct EditMetadata {
    paths: Vec<PathBuf>,
    dirty_layer_ids: BTreeSet<SceneMeshId>,
    hidden_layer_ids: Vec<SceneMeshId>,
    translucent_layer_opacity: HashMap<SceneMeshId, f32>,
    focused: Option<SceneMeshId>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum MeshSelectionDrag {
    Rect {
        origin: egui::Pos2,
        current: egui::Pos2,
    },
    Lasso {
        points: Vec<egui::Pos2>,
    },
}

/// Report an unexpected shared scene handle once per process.
fn report_shared_scene_edit(handles: usize) {
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    tracing::warn!(
        handles,
        "scene edited in place while another handle was alive; that reader \
         will not observe the edit, and the scene container is copied until \
         the handle is released"
    );
}

/// Mutable scene content under the single-owner rule.
fn scene_content_mut(scene: &mut Arc<Scene>) -> &mut Scene {
    let handles = Arc::strong_count(scene);
    debug_assert_eq!(
        handles, 1,
        "in-place scene edit while another Arc<Scene> is alive: the edit would \
         be invisible to that reader, and the scene container plus its \
         per-layer metadata are copied in the meantime"
    );
    if handles != 1 {
        report_shared_scene_edit(handles);
    }
    Arc::make_mut(scene)
}

/// Mutable access to a scene taken out of `DocumentState`; the caller must put
/// the same handle back. Debug builds assert that no other handle is alive.
pub(super) fn taken_scene_mut(scene: &mut Arc<Scene>) -> &mut Scene {
    scene_content_mut(scene)
}

impl DocumentState {
    pub(super) fn new() -> Self {
        Self {
            scene: None,
            current_paths: Vec::new(),
            departed_layer_paths: HashMap::new(),
            focused_layer_id: None,
            edit_metadata: None,
            content_revision: 0,
            edit_mode: EditModeController::default(),
            unsaved_edit_layer_ids: BTreeSet::new(),
            hidden_layer_stack: Vec::new(),
            translucent_layer_restore: HashMap::new(),
            mesh_selection_drag: None,
            load_queue_camera_reset: LoadQueueCameraReset::Idle,
            camera_modified_during_load: false,
            unsaved_drag_pose: false,
            unsaved_sculpt_stroke: false,
        }
    }

    /// Mutate the scene, which must hold the only scene handle.
    pub(super) fn live_scene_mut(&mut self) -> Option<&mut Scene> {
        let scene = self.scene.as_mut()?;
        Some(scene_content_mut(scene))
    }

    pub(super) fn mark_mesh_edits_unsaved(&mut self, layer_id: SceneMeshId) {
        self.content_revision = self.content_revision.wrapping_add(1);
        self.unsaved_edit_layer_ids.insert(layer_id);
    }

    /// Whether committed edits, an open Align drag, or a sculpt stroke need saving.
    pub(super) fn has_unsaved_mesh_edits(&self) -> bool {
        !self.unsaved_edit_layer_ids.is_empty()
            || self.unsaved_drag_pose
            || self.unsaved_sculpt_stroke
    }

    /// Whether replacing the scene would discard an active edit session or unsaved edits.
    pub(super) fn replacement_needs_guard(&self) -> bool {
        self.edit_mode.has_active_session() || self.has_unsaved_mesh_edits()
    }

    /// Whether closing would discard work.
    pub(super) fn close_needs_guard(&self) -> bool {
        self.has_unsaved_mesh_edits()
            || (self.edit_mode.has_active_session() && self.edit_mode.is_dirty())
            || self.edit_mode.is_busy()
    }

    /// Whether a Replace accepted at `content_revision_at_request` must be parked
    /// for the unsaved-work guard before it replaces the live scene.
    pub(super) fn replace_request_requires_guard(
        &self,
        content_revision_at_request: u64,
        dirty_at_request: bool,
    ) -> bool {
        (!dirty_at_request && self.edit_mode.has_active_session())
            || replace_result_requires_guard(
                content_revision_at_request,
                self.content_revision,
                dirty_at_request,
                self.replacement_needs_guard(),
                self.edit_mode.is_busy(),
            )
    }

    pub(super) fn begin_scene_install(&mut self) {
        self.content_revision = self.content_revision.wrapping_add(1);
    }

    pub(super) fn sync_edit_mode_to_scene(&mut self, scene: &Scene) {
        self.edit_mode.sync_to_scene(scene);
    }

    /// Replace the scene content after the structural owners dropped the outgoing one.
    pub(super) fn install_scene_content(&mut self, mut scene: Scene) {
        self.unsaved_sculpt_stroke = false;
        // A measured map describes one pose, so it must not survive an install.
        for entry in scene.meshes_mut() {
            if entry.overlay_kind() == Some(OverlayKind::Measured) {
                entry.clear_overlay();
            }
        }
        self.scene = Some(Arc::new(scene));
    }

    /// Install a scene rebuilt from the current one for a presentation-only
    /// change; measured overlays and unsaved tracking stay as they are.
    pub(super) fn replace_scene_handle(&mut self, scene: Scene) {
        self.scene = Some(Arc::new(scene));
    }

    pub(super) fn clear_mesh_selection_drag(&mut self) {
        self.mesh_selection_drag = None;
    }

    pub(super) fn take_scene_for_clear(&mut self) -> Option<Arc<Scene>> {
        self.content_revision = self.content_revision.wrapping_add(1);
        self.scene.take()
    }

    pub(super) fn clear_scene_content(&mut self) {
        self.unsaved_sculpt_stroke = false;
        self.unsaved_drag_pose = false;
        self.clear_unsaved_mesh_edits();
        self.hidden_layer_stack.clear();
        self.translucent_layer_restore.clear();
        self.focused_layer_id = None;
        self.scene = None;
    }

    pub(super) fn clear_scene_paths(&mut self) {
        self.current_paths.clear();
        self.departed_layer_paths.clear();
    }

    pub(super) fn finish_scene_clear(&mut self) {
        self.mesh_selection_drag = None;
        self.load_queue_camera_reset = LoadQueueCameraReset::Idle;
        self.camera_modified_during_load = false;
        self.edit_mode.clear();
        self.discard_edit_metadata();
    }

    pub(super) fn forget_unsaved_edits(&mut self, layers: &[SceneMeshId]) {
        for layer in layers {
            self.unsaved_edit_layer_ids.remove(layer);
        }
    }

    pub(super) fn clear_unsaved_mesh_edits(&mut self) {
        self.unsaved_edit_layer_ids.clear();
    }

    pub(super) fn capture_edit_metadata(&mut self) {
        if self.edit_metadata.is_none() {
            self.edit_metadata = Some(EditMetadata {
                paths: self.current_paths.clone(),
                dirty_layer_ids: self.unsaved_edit_layer_ids.clone(),
                hidden_layer_ids: self.hidden_layer_stack.clone(),
                translucent_layer_opacity: self.translucent_layer_restore.clone(),
                focused: self.focused_layer_id,
            });
        }
    }

    pub(super) fn restore_edit_metadata(&mut self) {
        if let Some(metadata) = self.edit_metadata.take() {
            self.current_paths = metadata.paths;
            self.unsaved_edit_layer_ids = metadata.dirty_layer_ids;
            self.hidden_layer_stack = metadata.hidden_layer_ids;
            self.translucent_layer_restore = metadata.translucent_layer_opacity;
            self.focused_layer_id = metadata.focused;
        }
    }

    pub(super) fn discard_edit_metadata(&mut self) {
        self.edit_metadata = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use occluview_core::{Mesh, SceneMesh, Vertex};

    fn layer_id() -> SceneMeshId {
        let mesh = Mesh::new(
            Some("unsaved-test".to_string()),
            vec![
                Vertex::at(glam::Vec3::new(-1.0, -1.0, 0.0)),
                Vertex::at(glam::Vec3::new(1.0, -1.0, 0.0)),
                Vertex::at(glam::Vec3::new(1.0, 1.0, 0.0)),
                Vertex::at(glam::Vec3::new(-1.0, 1.0, 0.0)),
            ],
            vec![0, 1, 2, 0, 2, 3],
        )
        .expect("test mesh");
        SceneMesh::new(mesh).id()
    }

    #[test]
    fn document_starts_empty_without_unsaved_edits() {
        let document = DocumentState::new();

        assert!(document.scene.is_none());
        assert!(!document.has_unsaved_mesh_edits());
    }

    #[test]
    fn unsaved_tracking_round_trips_per_layer() {
        let mut document = DocumentState::new();
        let layer = layer_id();

        document.mark_mesh_edits_unsaved(layer);
        assert!(document.has_unsaved_mesh_edits());
        document.forget_unsaved_edits(&[layer]);
        assert!(!document.has_unsaved_mesh_edits());

        document.mark_mesh_edits_unsaved(layer);
        document.clear_unsaved_mesh_edits();
        assert!(!document.has_unsaved_mesh_edits());
    }

    #[test]
    fn scene_clear_discards_captured_edit_metadata() {
        let mut document = DocumentState::new();
        document.current_paths = vec![PathBuf::from("stale.stl")];
        document.hidden_layer_stack = vec![layer_id()];
        document.capture_edit_metadata();

        document.clear_scene_content();
        document.clear_scene_paths();
        document.finish_scene_clear();

        let fresh_path = PathBuf::from("fresh.stl");
        document.current_paths = vec![fresh_path.clone()];
        document.capture_edit_metadata();
        document.restore_edit_metadata();

        assert_eq!(document.current_paths, vec![fresh_path]);
        assert!(document.hidden_layer_stack.is_empty());
    }

    #[test]
    fn clearing_scene_content_clears_the_focused_layer() {
        let mut document = DocumentState::new();
        document.focused_layer_id = Some(layer_id());

        document.clear_scene_content();

        assert!(document.focused_layer_id.is_none());
    }

    #[test]
    fn clearing_scene_content_clears_the_unsaved_drag_pose_marker() {
        let mut document = DocumentState::new();
        document.unsaved_drag_pose = true;

        document.clear_scene_content();

        assert!(!document.unsaved_drag_pose);
        assert!(!document.has_unsaved_mesh_edits());
    }
}
