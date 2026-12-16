//! The transfer command: preflight, record, and apply.

use super::error::TransferError;
use super::record::{MoveDirection, TransferIntent, transfer_payload_bytes};
use crate::app::OccluViewApp;
use crate::app::workspace::commands::{LayerIds, SplitSide, TransferDestination};
use crate::app::workspace::history::{AutoCreatedDestination, TransferRecord};
use crate::app::workspace::id::SceneKey;
use crate::app::workspace::layout::WorkspaceLayout;
use crate::app::workspace::state::SceneSession;
use crate::i18n::message_id;

struct TransferPreparation<'a> {
    source: SceneKey,
    destination_key: SceneKey,
    layers: &'a LayerIds,
    active_before: SceneKey,
    auto_created: &'a Option<AutoCreatedDestination>,
}

impl OccluViewApp {
    /// Moves layers into an existing scene or one created beside `source`.
    /// Reserves the history budget before either document changes; a rejected commit rolls back.
    pub(in crate::app) fn transfer_layers(
        &mut self,
        source: SceneKey,
        destination: TransferDestination,
        layers: LayerIds,
    ) -> Result<(), TransferError> {
        let active_before = self.workspace.input.active().scene;
        let source_index = self.preflight_transfer(source, active_before)?;
        let (destination_key, auto_created) =
            self.resolve_transfer_destination(source, source_index, destination)?;
        let (record, history_id) = self.prepare_transfer_history(TransferPreparation {
            source,
            destination_key,
            layers: &layers,
            active_before,
            auto_created: &auto_created,
        })?;
        self.apply_and_commit_transfer(&record, history_id)?;
        self.finish_transfer_status(source, destination_key, &layers)
    }

    fn resolve_transfer_destination(
        &mut self,
        source: SceneKey,
        source_index: usize,
        destination: TransferDestination,
    ) -> Result<(SceneKey, Option<AutoCreatedDestination>), TransferError> {
        let result = match destination {
            TransferDestination::Existing(key) => {
                if key == source {
                    return Err(TransferError::SameScene);
                }
                if !self.workspace.scenes.iter().any(|scene| scene.key == key) {
                    return Err(TransferError::StaleTarget);
                }
                (key, None)
            }
            TransferDestination::CreateBeside {
                scene: destination,
                pane,
                side,
            } => {
                if self.workspace.scenes.len() >= 2 {
                    return Err(TransferError::TwoSceneLimit);
                }
                if self.workspace.scenes.iter().any(|scene| scene.pane == pane) {
                    return Err(TransferError::ViewportInUse);
                }
                if self
                    .workspace
                    .scenes
                    .iter()
                    .any(|scene| scene.key.id == destination.id)
                {
                    return Err(TransferError::SceneIdInUse);
                }
                let name = self.ui.locale.tr_with(
                    message_id!("workspace-scene-name"),
                    &[("number", &destination.id.get().to_string())],
                );
                let session = self
                    .make_scene_session(destination, pane, name.clone())
                    .map_err(|error| TransferError::SceneCreateFailed {
                        detail: error.to_string(),
                    })?;
                self.workspace.scenes.try_reserve(1).map_err(|error| {
                    TransferError::SceneCreateFailed {
                        detail: error.to_string(),
                    }
                })?;
                self.workspace.scenes.push(session);
                let anchor_pane = self.workspace.scenes[source_index].pane;
                let (left, right) = match side {
                    SplitSide::Left => (pane, anchor_pane),
                    SplitSide::Right => (anchor_pane, pane),
                };
                let layout_with_destination = WorkspaceLayout::SideBySide {
                    left,
                    right,
                    ratio: 0.5,
                };
                (
                    destination,
                    Some(AutoCreatedDestination {
                        pane_id: pane,
                        name,
                        previous_layout: self.workspace.layout,
                        previous_saved_split: self.workspace.saved_split,
                        layout_with_destination,
                        preserve_on_undo: false,
                        retained_after_undo: false,
                    }),
                )
            }
        };
        Ok(result)
    }

    fn prepare_transfer_history(
        &mut self,
        preparation: TransferPreparation<'_>,
    ) -> Result<(TransferRecord, u64), TransferError> {
        let TransferPreparation {
            source,
            destination_key,
            layers,
            active_before,
            auto_created,
        } = preparation;
        if self.loader.has_work_for(destination_key) {
            self.remove_auto_created_destination(auto_created.as_ref(), destination_key);
            return Err(TransferError::WaitLoad);
        }
        if !self
            .workspace
            .scenes
            .iter()
            .any(|scene| scene.key == destination_key)
        {
            self.remove_auto_created_destination(auto_created.as_ref(), destination_key);
            return Err(TransferError::StaleTarget);
        }
        if let Err(error) = self.ensure_transfer_ready(destination_key) {
            self.remove_auto_created_destination(auto_created.as_ref(), destination_key);
            return Err(error);
        }
        let record = match self.make_transfer_record(TransferIntent {
            source,
            destination: destination_key,
            layers,
            active_before,
            auto_created_destination: auto_created.clone(),
        }) {
            Ok(record) => record,
            Err(error) => {
                self.remove_auto_created_destination(auto_created.as_ref(), destination_key);
                return Err(error);
            }
        };
        let bytes = transfer_payload_bytes(&record);
        let prepare_result = {
            self.workspace
                .history
                .borrow_mut()
                .prepare_transfer(record.clone(), bytes)
        };
        match prepare_result {
            Ok(history_id) => Ok((record, history_id)),
            Err(error) => {
                self.remove_auto_created_destination(auto_created.as_ref(), destination_key);
                Err(error.into())
            }
        }
    }

    fn apply_and_commit_transfer(
        &mut self,
        record: &TransferRecord,
        history_id: u64,
    ) -> Result<(), TransferError> {
        let result = self.apply_transfer_transaction(record, MoveDirection::Apply);
        if let Err(error) = result {
            self.workspace
                .history
                .borrow_mut()
                .discard_pending(history_id);
            self.remove_auto_created_destination(
                record.auto_created_destination.as_ref(),
                record.destination,
            );
            return Err(error);
        }
        if let Some(auto) = record.auto_created_destination.as_ref() {
            self.workspace.layout = auto.layout_with_destination;
            self.workspace.saved_split = Some(auto.layout_with_destination);
            self.workspace.scene_tab_rects.clear();
        }
        let commit_result = self
            .workspace
            .history
            .borrow_mut()
            .commit_transfer(history_id);
        if let Err(error) = commit_result {
            // A commit error means the journal changed after the reservation; undo the
            // applied move before returning.
            let rollback = self.apply_transfer_transaction(record, MoveDirection::Undo);
            self.workspace
                .history
                .borrow_mut()
                .discard_pending(history_id);
            if let Some(auto) = record.auto_created_destination.as_ref() {
                self.remove_auto_created_destination(Some(auto), record.destination);
            }
            // Rollback activation is best effort; the commit error is returned below.
            drop(self.activate_scene(record.active_scene_before));
            return Err(TransferError::CommitFailed {
                detail: Box::new(error.into()),
                rollback: rollback.err().map(Box::new),
            });
        }
        Ok(())
    }

    fn finish_transfer_status(
        &mut self,
        source: SceneKey,
        destination_key: SceneKey,
        layers: &LayerIds,
    ) -> Result<(), TransferError> {
        // The destination was validated before the commit, so activation holds.
        self.activate_scene(destination_key)?;
        self.resync_scenes_after_transfer(source, destination_key, source, layers.as_slice());
        let scene_name = self
            .scene_name(destination_key)
            .unwrap_or_else(|| self.ui.locale.tr(message_id!("workspace-scene-fallback")));
        let message = self.ui.locale.tr_with(
            message_id!("workspace-layer-move-scene"),
            &[("scene", &scene_name)],
        );
        self.workspace_status(destination_key, message);
        Ok(())
    }

    /// Rejects a transfer while a dialog, gesture, load, or unsaved edit blocks the source;
    /// returns the source scene index.
    fn preflight_transfer(
        &self,
        source: SceneKey,
        active_before: SceneKey,
    ) -> Result<usize, TransferError> {
        if self.ui.command_dialog_open() {
            return Err(TransferError::CloseDialog);
        }
        if self.workspace.input.capture().is_some() {
            return Err(TransferError::WaitGesture);
        }

        let source_index = self
            .workspace
            .scenes
            .iter()
            .position(|scene| scene.key == source)
            .ok_or(TransferError::StaleTarget)?;
        if self.loader.has_work_for(source) {
            return Err(TransferError::WaitLoad);
        }
        self.ensure_transfer_ready(source)?;
        if !self
            .workspace
            .scenes
            .iter()
            .any(|scene| scene.key == active_before)
        {
            return Err(TransferError::StaleTarget);
        }

        Ok(source_index)
    }

    /// Rejects a missing `key` or a scene with edit, drag, align, sculpt, or bridge-split
    /// work in progress.
    pub(super) fn ensure_transfer_ready(&self, key: SceneKey) -> Result<(), TransferError> {
        let scene = self
            .workspace
            .scenes
            .iter()
            .find(|scene| scene.key == key)
            .ok_or(TransferError::StaleTarget)?;
        if scene.document.edit_mode.has_active_session()
            || scene.document.edit_mode.is_busy()
            || self
                .workspace
                .history
                .borrow()
                .has_active_edit_checkpoint(key)
        {
            return Err(TransferError::WaitEdit);
        }
        if scene.document.unsaved_drag_pose
            || scene.tools.align.drag.is_some()
            || scene
                .tools
                .align
                .worker
                .as_ref()
                .is_some_and(crate::align::worker::AlignWorker::is_busy)
            || scene.document.unsaved_sculpt_stroke
            || scene.tools.sculpt.is_busy()
            || scene.tools.bridge_split_active()
        {
            return Err(TransferError::WaitEdit);
        }
        Ok(())
    }

    /// Requests input activation of the scene `key`; fails when no open scene has it.
    pub(super) fn activate_scene(&mut self, key: SceneKey) -> Result<(), TransferError> {
        let target = self
            .workspace
            .scenes
            .iter()
            .find(|scene| scene.key == key)
            .map(SceneSession::target)
            .ok_or(TransferError::StaleTarget)?;
        // The target was validated; activation may defer until input is idle.
        let _ = self.workspace.input.request_activation(target);
        Ok(())
    }

    fn scene_name(&self, key: SceneKey) -> Option<String> {
        self.workspace
            .scenes
            .iter()
            .find(|scene| scene.key == key)
            .map(|scene| scene.name.clone())
    }

    /// Removes `destination` when `auto` is present, restores the previous layout and
    /// saved split, and clears the scene tab rectangles.
    pub(super) fn remove_auto_created_destination(
        &mut self,
        auto: Option<&AutoCreatedDestination>,
        destination: SceneKey,
    ) {
        let Some(auto) = auto else { return };
        self.workspace
            .scenes
            .retain(|scene| scene.key != destination);
        self.workspace.layout = auto.previous_layout;
        self.workspace.saved_split = auto.previous_saved_split;
        self.workspace.scene_tab_rects.clear();
    }
}
