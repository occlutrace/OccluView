//! Applying one transfer transaction to both documents.

use std::collections::HashMap;

use occluview_core::{Scene, SceneMesh, SceneMeshId};

use super::record::{DocumentDraft, MoveDirection};
use crate::app::OccluViewApp;
use crate::app::workspace::history::TransferRecord;
use crate::app::workspace::state::{SceneSession, WorkspaceState};
use crate::i18n::{LocaleManager, message_id};
use crate::viewer::home_camera_for_scene;

impl OccluViewApp {
    /// Applies `record` in `direction` to both session documents.
    ///
    /// Each side is changed in a draft first; both documents are installed only after
    /// both drafts succeed.
    pub(super) fn apply_transfer_transaction(
        &mut self,
        record: &TransferRecord,
        direction: MoveDirection,
    ) -> Result<(), String> {
        let source_index = self
            .workspace
            .scenes
            .iter()
            .position(|scene| scene.key == record.source)
            .ok_or_else(|| {
                self.ui
                    .locale
                    .tr(message_id!("workspace-transfer-source-closed"))
            })?;
        let destination_index = self
            .workspace
            .scenes
            .iter()
            .position(|scene| scene.key == record.destination)
            .ok_or_else(|| {
                self.ui
                    .locale
                    .tr(message_id!("workspace-transfer-destination-closed"))
            })?;
        if source_index == destination_index {
            return Err(self.ui.locale.tr(message_id!("workspace-transfer-self")));
        }

        let (source_session, destination_session) =
            two_sessions_mut(&mut self.workspace, source_index, destination_index);
        let mut source = DocumentDraft::from_document(&source_session.document);
        let mut destination = DocumentDraft::from_document(&destination_session.document);

        match direction {
            MoveDirection::Apply | MoveDirection::Redo => {
                move_forward(&mut source, &mut destination, record, &self.ui.locale)?;
            }
            MoveDirection::Undo => {
                move_backward(&mut source, &mut destination, record, &self.ui.locale)?;
            }
        }

        if direction == MoveDirection::Undo {
            source.focused_layer_id =
                available_focus(record.source_focused_layer_before, &source.scene);
            destination.focused_layer_id =
                available_focus(record.destination_focused_layer_before, &destination.scene);
            if record.destination_was_uninitialized
                && record.auto_created_destination.is_none()
                && destination.scene.meshes().is_empty()
            {
                destination.was_uninitialized = true;
            }
        } else {
            if source
                .focused_layer_id
                .is_some_and(|id| record.layers.iter().any(|item| item.layer_id == id))
            {
                source.focused_layer_id = source.scene.meshes().first().map(SceneMesh::id);
            }
            if destination.focused_layer_id.is_none() {
                destination.focused_layer_id = record.layers.first().map(|item| item.layer_id);
            }
            destination.was_uninitialized = false;
        }

        source.install_into(&mut source_session.document, false);
        let restore_destination_uninitialized =
            destination.was_uninitialized && record.auto_created_destination.is_none();
        destination.install_into(
            &mut destination_session.document,
            restore_destination_uninitialized,
        );

        ensure_home_camera(source_session);
        ensure_home_camera(destination_session);
        Ok(())
    }
}

/// Clears the camera when `session` has no scene, and gives it a home camera when it
/// has layers and no camera yet.
fn ensure_home_camera(session: &mut SceneSession) {
    let Some(scene) = session.document.scene.as_deref() else {
        session.render.camera = None;
        return;
    };
    if session.render.camera.is_none() && !scene.meshes().is_empty() {
        session.render.camera = Some(home_camera_for_scene(scene));
    }
}

/// The two distinct sessions at `source_index` and `destination_index`, source first.
///
/// Panics when an index is out of bounds or the two indices are equal.
fn two_sessions_mut(
    workspace: &mut WorkspaceState,
    source_index: usize,
    destination_index: usize,
) -> (&mut SceneSession, &mut SceneSession) {
    if source_index < destination_index {
        let (left, right) = workspace.scenes.split_at_mut(destination_index);
        (&mut left[source_index], &mut right[0])
    } else {
        let (left, right) = workspace.scenes.split_at_mut(source_index);
        (&mut right[0], &mut left[destination_index])
    }
}

fn move_forward(
    source: &mut DocumentDraft,
    destination: &mut DocumentDraft,
    record: &TransferRecord,
    locale: &LocaleManager,
) -> Result<(), String> {
    // Keep live layer state so saves and material changes survive replay.
    let mut positions = record
        .layers
        .iter()
        .map(|item| {
            source
                .scene
                .meshes()
                .iter()
                .position(|layer| layer.id() == item.layer_id)
                .map(|index| (index, item.layer_id))
                .ok_or_else(|| locale.tr(message_id!("workspace-transfer-layer-changed-scenes")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if record.layers.iter().any(|item| {
        destination
            .scene
            .meshes()
            .iter()
            .any(|layer| layer.id() == item.layer_id)
    }) {
        return Err(locale.tr(message_id!("workspace-transfer-already-in-destination")));
    }
    positions.sort_by_key(|(index, _)| std::cmp::Reverse(*index));

    let mut moved = HashMap::with_capacity(positions.len());
    for (index, id) in positions {
        let layer = source
            .scene
            .remove(index)
            .ok_or_else(|| locale.tr(message_id!("workspace-transfer-source-layer-gone")))?;
        let current_path = source.current_paths.remove(index);
        let source_hidden_position = source
            .hidden_layer_stack
            .iter()
            .position(|entry| *entry == id);
        source.hidden_layer_stack.retain(|entry| *entry != id);
        let was_dirty = source.unsaved_edit_layer_ids.remove(&id);
        let translucent_restore = source.translucent_layer_restore.remove(&id);
        moved.insert(
            id,
            (
                layer,
                current_path,
                was_dirty,
                source_hidden_position,
                translucent_restore,
            ),
        );
    }

    let mut hidden_restore = Vec::new();
    for item in &record.layers {
        let Some((layer, path, was_dirty, source_hidden, translucent)) =
            moved.remove(&item.layer_id)
        else {
            return Err(locale.tr(message_id!("workspace-transfer-payload-missing-layer")));
        };
        let destination_index = item.destination_index.min(destination.scene.meshes().len());
        destination.scene.insert(destination_index, layer.clone());
        destination.current_paths.insert(destination_index, path);
        if was_dirty {
            destination.unsaved_edit_layer_ids.insert(layer.id());
        }
        if source_hidden.is_some() {
            hidden_restore.push((
                item.destination_hidden_stack_position.unwrap_or(usize::MAX),
                layer.id(),
            ));
        }
        if let Some(value) = translucent {
            destination
                .translucent_layer_restore
                .insert(layer.id(), value);
        }
    }
    hidden_restore.sort_by_key(|(position, _)| *position);
    for (position, id) in hidden_restore {
        let index = position.min(destination.hidden_layer_stack.len());
        destination.hidden_layer_stack.insert(index, id);
    }
    Ok(())
}

fn move_backward(
    source: &mut DocumentDraft,
    destination: &mut DocumentDraft,
    record: &TransferRecord,
    locale: &LocaleManager,
) -> Result<(), String> {
    // Return live destination state to the source; the layer may have changed since transfer.
    let mut positions = record
        .layers
        .iter()
        .map(|item| {
            destination
                .scene
                .meshes()
                .iter()
                .position(|layer| layer.id() == item.layer_id)
                .map(|index| (index, item.layer_id))
                .ok_or_else(|| {
                    locale.tr(message_id!("workspace-transfer-layer-not-in-destination"))
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if record.layers.iter().any(|item| {
        source
            .scene
            .meshes()
            .iter()
            .any(|layer| layer.id() == item.layer_id)
    }) {
        return Err(locale.tr(message_id!("workspace-transfer-already-in-source")));
    }
    positions.sort_by_key(|(index, _)| std::cmp::Reverse(*index));

    let mut moved = HashMap::with_capacity(positions.len());
    for (index, id) in positions {
        let layer = destination
            .scene
            .remove(index)
            .ok_or_else(|| locale.tr(message_id!("workspace-transfer-destination-layer-gone")))?;
        let current_path = destination.current_paths.remove(index);
        let destination_hidden_position = destination
            .hidden_layer_stack
            .iter()
            .position(|entry| *entry == id);
        destination.hidden_layer_stack.retain(|entry| *entry != id);
        let was_dirty = destination.unsaved_edit_layer_ids.remove(&id);
        let translucent_restore = destination.translucent_layer_restore.remove(&id);
        moved.insert(
            id,
            (
                layer,
                current_path,
                was_dirty,
                destination_hidden_position,
                translucent_restore,
            ),
        );
    }

    let mut hidden_restore = Vec::new();
    let mut ordered = record.layers.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|item| item.source_index);
    for item in ordered {
        let Some((layer, path, was_dirty, destination_hidden, translucent)) =
            moved.remove(&item.layer_id)
        else {
            return Err(locale.tr(message_id!("workspace-transfer-payload-missing-layer")));
        };
        let source_index = item.source_index.min(source.scene.meshes().len());
        source.scene.insert(source_index, layer.clone());
        source.current_paths.insert(source_index, path);
        if was_dirty {
            source.unsaved_edit_layer_ids.insert(layer.id());
        }
        if destination_hidden.is_some() {
            hidden_restore.push((
                item.source_hidden_stack_position.unwrap_or(usize::MAX),
                layer.id(),
            ));
        }
        if let Some(value) = translucent {
            source.translucent_layer_restore.insert(layer.id(), value);
        }
    }
    // Recorded positions are restored in ascending order so the stack matches the
    // pre-transfer order.
    hidden_restore.sort_by_key(|(position, _)| *position);
    for (position, id) in hidden_restore {
        let index = position.min(source.hidden_layer_stack.len());
        source.hidden_layer_stack.insert(index, id);
    }
    Ok(())
}

fn available_focus(requested: Option<SceneMeshId>, scene: &Scene) -> Option<SceneMeshId> {
    requested
        .filter(|id| scene.meshes().iter().any(|layer| layer.id() == *id))
        .or_else(|| scene.meshes().first().map(SceneMesh::id))
}

#[cfg(test)]
mod tests {
    use super::{available_focus, two_sessions_mut};
    use crate::app::workspace::state::{SceneSession, WorkspaceState};
    use occluview_core::{Mesh, Scene, SceneMesh};

    #[test]
    fn two_sessions_mut_returns_source_then_destination_for_both_index_orders() {
        let mut workspace = WorkspaceState::new(None, "first".to_owned());
        let key = workspace.ids.allocate_scene().expect("second scene key");
        let pane = workspace.ids.allocate_pane_id().expect("second pane id");
        let session = SceneSession::new(key, pane, "second".to_owned(), None, &workspace.history);
        workspace.scenes.push(session);

        let (source, destination) = two_sessions_mut(&mut workspace, 0, 1);
        assert_eq!(source.name, "first");
        assert_eq!(destination.name, "second");

        let (source, destination) = two_sessions_mut(&mut workspace, 1, 0);
        assert_eq!(source.name, "second");
        assert_eq!(destination.name, "first");
    }

    #[test]
    fn available_focus_falls_back_to_the_first_layer() {
        let first = SceneMesh::new(std::sync::Arc::new(Mesh::empty()));
        let first_id = first.id();
        let mut scene = Scene::new();
        scene.add(first);
        scene.add(SceneMesh::new(std::sync::Arc::new(Mesh::empty())));
        let missing = SceneMesh::new(std::sync::Arc::new(Mesh::empty())).id();

        assert_eq!(available_focus(Some(first_id), &scene), Some(first_id));
        assert_eq!(available_focus(Some(missing), &scene), Some(first_id));
        assert_eq!(available_focus(None, &scene), Some(first_id));
        assert_eq!(available_focus(None, &Scene::new()), None);
    }
}
