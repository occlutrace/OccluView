//! The record a two-scene transfer commits.

use std::collections::{BTreeSet, HashMap};
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::Arc;

use occluview_core::{Scene, SceneMeshId};

use crate::app::scene::reconcile_scene_paths;
use crate::app::state_document::DocumentState;
use crate::app::workspace::commands::LayerIds;
use crate::app::workspace::history::{AutoCreatedDestination, TransferRecord, TransferredLayer};
use crate::app::workspace::id::SceneKey;
use crate::app::OccluViewApp;
use crate::i18n::message_id;

/// Direction a transfer record is replayed in; `Apply` and `Redo` both move layers forward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MoveDirection {
    Apply,
    Undo,
    Redo,
}

impl MoveDirection {
    /// The direction that reverses `self`; `Apply` and `Redo` both reverse to `Undo`.
    pub(super) fn opposite(self) -> Self {
        match self {
            Self::Apply | Self::Redo => Self::Undo,
            Self::Undo => Self::Redo,
        }
    }
}

/// Draft of one document in a two-document transaction; layer records are cloned,
/// geometry stays shared.
pub(super) struct DocumentDraft {
    pub(super) scene: Scene,
    pub(super) was_uninitialized: bool,
    pub(super) current_paths: Vec<PathBuf>,
    pub(super) focused_layer_id: Option<SceneMeshId>,
    pub(super) unsaved_edit_layer_ids: BTreeSet<SceneMeshId>,
    pub(super) hidden_layer_stack: Vec<SceneMeshId>,
    pub(super) translucent_layer_restore: HashMap<SceneMeshId, f32>,
}

/// Inputs to `make_transfer_record`: source and destination scenes, layers, prior active scene, and auto-created destination.
pub(super) struct TransferIntent<'a> {
    pub(super) source: SceneKey,
    pub(super) destination: SceneKey,
    pub(super) layers: &'a LayerIds,
    pub(super) active_before: SceneKey,
    pub(super) auto_created_destination: Option<AutoCreatedDestination>,
}

impl DocumentDraft {
    /// Snapshots `document` into a draft with reconciled layer paths and layer state.
    pub(super) fn from_document(document: &DocumentState) -> Self {
        let was_uninitialized = document.scene.is_none();
        let scene = document
            .scene
            .as_deref()
            .cloned()
            .unwrap_or_else(Scene::new);
        let current_paths = reconcile_scene_paths(&scene, &document.current_paths, &scene);
        Self {
            scene,
            was_uninitialized,
            current_paths,
            focused_layer_id: document.focused_layer_id,
            unsaved_edit_layer_ids: document.unsaved_edit_layer_ids.clone(),
            hidden_layer_stack: document.hidden_layer_stack.clone(),
            translucent_layer_restore: document.translucent_layer_restore.clone(),
        }
    }

    /// Writes the draft into `document`; an empty draft becomes no scene when `restore_uninitialized`.
    pub(super) fn install_into(self, document: &mut DocumentState, restore_uninitialized: bool) {
        let keep_none = restore_uninitialized && self.scene.meshes().is_empty();
        document.scene = if keep_none {
            None
        } else {
            Some(Arc::new(self.scene))
        };
        document.current_paths = self.current_paths;
        document.focused_layer_id = self.focused_layer_id;
        document.unsaved_edit_layer_ids = self.unsaved_edit_layer_ids;
        document.hidden_layer_stack = self.hidden_layer_stack;
        document.translucent_layer_restore = self.translucent_layer_restore;
        document.content_revision = document.content_revision.wrapping_add(1);
        document.mesh_selection_drag = None;
        if let Some(scene) = document.scene.as_deref() {
            document.edit_mode.sync_after_transfer(scene);
        }
    }
}

impl OccluViewApp {
    /// Builds the record for `intent` from the live documents; fails when either scene is
    /// gone, the source has no document, or a selected layer is missing, listed twice, or
    /// already in the destination.
    #[expect(
        clippy::too_many_lines,
        reason = "validates both scenes and builds the transfer record in one pass"
    )]
    pub(super) fn make_transfer_record(
        &self,
        intent: TransferIntent<'_>,
    ) -> Result<TransferRecord, String> {
        let TransferIntent {
            source,
            destination,
            layers: requested,
            active_before,
            auto_created_destination,
        } = intent;
        let source_index = self
            .workspace
            .scenes
            .iter()
            .position(|scene| scene.key == source)
            .ok_or_else(|| {
                self.ui
                    .locale
                    .tr(message_id!("workspace-transfer-source-closed"))
            })?;
        let destination_index = self
            .workspace
            .scenes
            .iter()
            .position(|scene| scene.key == destination)
            .ok_or_else(|| {
                self.ui
                    .locale
                    .tr(message_id!("workspace-transfer-destination-closed"))
            })?;
        let source_session = &self.workspace.scenes[source_index];
        let destination_session = &self.workspace.scenes[destination_index];
        let source_scene = source_session.document.scene.as_deref().ok_or_else(|| {
            self.ui
                .locale
                .tr(message_id!("workspace-transfer-source-empty"))
        })?;
        let source_paths = reconcile_scene_paths(
            source_scene,
            &source_session.document.current_paths,
            source_scene,
        );
        let destination_scene = destination_session.document.scene.as_deref();
        let destination_count = destination_scene.map_or(0, |scene| scene.meshes().len());
        let requested_ids: BTreeSet<_> = requested.as_slice().iter().copied().collect();
        if requested_ids.len() != requested.as_slice().len() {
            return Err(self
                .ui
                .locale
                .tr(message_id!("workspace-transfer-duplicate-layer")));
        }
        let source_rows = source_scene
            .meshes()
            .iter()
            .enumerate()
            .filter(|(_, layer)| requested_ids.contains(&layer.id()))
            .map(|(index, layer)| (index, layer.clone()))
            .collect::<Vec<_>>();
        if source_rows.len() != requested_ids.len() {
            return Err(self
                .ui
                .locale
                .tr(message_id!("workspace-transfer-layer-missing")));
        }

        let mut destination_hidden_index = destination_session.document.hidden_layer_stack.len();
        let mut transfer_layers = Vec::with_capacity(source_rows.len());
        for (ordinal, (source_layer_index, layer)) in source_rows.into_iter().enumerate() {
            if destination_scene.is_some_and(|scene| {
                scene
                    .meshes()
                    .iter()
                    .any(|existing| existing.id() == layer.id())
            }) {
                return Err(self
                    .ui
                    .locale
                    .tr(message_id!("workspace-transfer-destination-contains-layer")));
            }
            let source_hidden_stack_position = source_session
                .document
                .hidden_layer_stack
                .iter()
                .position(|hidden| *hidden == layer.id());
            let destination_hidden_stack_position = source_hidden_stack_position.map(|_| {
                let position = destination_hidden_index;
                destination_hidden_index = destination_hidden_index.saturating_add(1);
                position
            });
            let source_path = source_paths
                .get(source_layer_index)
                .filter(|path| !path.as_os_str().is_empty())
                .cloned();
            transfer_layers.push(TransferredLayer {
                layer_id: layer.id(),
                source_index: source_layer_index,
                destination_index: destination_count + ordinal,
                source_path,
                source_hidden_stack_position,
                destination_hidden_stack_position,
            });
        }

        Ok(TransferRecord {
            source,
            destination,
            layers: transfer_layers,
            auto_created_destination,
            destination_was_uninitialized: destination_session.document.scene.is_none(),
            source_focused_layer_before: source_session.document.focused_layer_id,
            destination_focused_layer_before: destination_session.document.focused_layer_id,
            active_scene_before: active_before,
            active_scene_after: destination,
        })
    }
}

/// Estimated resident bytes of `record` for the history budget; paths and the created scene
/// name are counted in full, allocator overhead is not.
pub(super) fn transfer_payload_bytes(record: &TransferRecord) -> usize {
    let layers = record.layers.iter().fold(0usize, |bytes, item| {
        bytes
            .saturating_add(size_of::<TransferredLayer>())
            .saturating_add(
                item.source_path
                    .as_ref()
                    .map_or(0, |path| path.as_os_str().len()),
            )
    });
    size_of::<TransferRecord>()
        .saturating_add(layers)
        .saturating_add(
            record
                .auto_created_destination
                .as_ref()
                .map_or(0, |destination| destination.name.len()),
        )
}
