//! Undo and redo across the workspace journal and transfer records.

use std::collections::BTreeSet;

use crate::app::OccluViewApp;
use crate::app::workspace::history::{
    AutoCreatedDestination, HistoryDirection, HistoryNavigateError, HistoryStepKind, TransferRecord,
};
use crate::app::workspace::id::SceneKey;
use crate::app::workspace::state::SceneSession;
use crate::i18n::{LocaleManager, message_id};

use super::record::MoveDirection;

struct HistoryNavigationRollback<'a> {
    history_id: u64,
    before: &'a TransferRecord,
    working: &'a TransferRecord,
    applied: MoveDirection,
    rekeyed: bool,
}

struct TransferNavigationPlan {
    retain_destination: bool,
    recreate_destination: bool,
}

impl OccluViewApp {
    /// Undo or redo the head step of `scene_key`'s timeline; a transfer step moves both documents.
    pub(in crate::app) fn navigate_workspace_history(
        &mut self,
        scene_key: SceneKey,
        direction: HistoryDirection,
    ) -> Result<(), String> {
        if self.ui.command_dialog_open() {
            return Err(self.ui.locale.tr(message_id!("workspace-close-dialog")));
        }
        let step = self
            .workspace
            .history
            .borrow()
            .top_step(Some(scene_key), direction);
        let Some(step) = step else {
            let message = self.ui.locale.tr(match direction {
                HistoryDirection::Undo => message_id!("undo-nothing"),
                HistoryDirection::Redo => message_id!("redo-nothing"),
            });
            self.workspace_status(scene_key, message);
            return Ok(());
        };

        if step.kind != HistoryStepKind::Transfer {
            let ctx = self.ui.repaint_ctx.clone();
            let Some(mut scene) = self.scene_context(scene_key) else {
                return Err(self.ui.locale.tr(message_id!("workspace-stale-target")));
            };
            if scene.tools.sculpt.is_busy()
                || scene.document.edit_mode.is_busy()
                || scene.document.edit_mode.has_active_session()
                || scene.tools.align.drag.is_some()
                || scene.document.unsaved_drag_pose
            {
                return Err(self.ui.locale.tr(message_id!("workspace-wait-edit")));
            }
            scene.apply_history_navigation_now(direction == HistoryDirection::Redo, &ctx);
            return Ok(());
        }

        self.navigate_transfer_history(step.command_id, direction)
    }

    fn navigate_transfer_history(
        &mut self,
        history_id: u64,
        direction: HistoryDirection,
    ) -> Result<(), String> {
        let record = self.transfer_record_for_navigation(history_id, direction)?;
        let plan = self.plan_transfer_navigation(&record, history_id, direction)?;

        let staged = if plan.recreate_destination {
            Some(self.stage_recreated_destination(&record, history_id)?)
        } else {
            None
        };

        if direction == HistoryDirection::Redo && !plan.recreate_destination {
            self.workspace
                .scenes
                .iter()
                .find(|scene| scene.key == record.destination)
                .ok_or_else(|| self.ui.locale.tr(message_id!("workspace-stale-target")))?;
        }

        let mut applied_record = record.clone();
        if let Some(scene) = staged.as_ref() {
            applied_record.destination = scene.key;
            applied_record.active_scene_after = scene.key;
        }

        if let Some(scene) = staged {
            self.push_staged_destination(scene)?;
        }

        let move_direction = navigation_move_direction(direction);
        if let Err(error) = self.apply_transfer_transaction(&applied_record, move_direction) {
            if plan.recreate_destination {
                self.workspace
                    .scenes
                    .retain(|scene| scene.key != applied_record.destination);
            }
            return Err(error);
        }

        let mut record_with_flags = applied_record.clone();
        if let Some(created) = record_with_flags.auto_created_destination.as_mut() {
            if direction == HistoryDirection::Undo {
                created.preserve_on_undo = plan.retain_destination;
                created.retained_after_undo = plan.retain_destination;
            } else {
                created.retained_after_undo = false;
            }
        }

        if plan.recreate_destination {
            self.rekey_recreated_destination(history_id, &record, &applied_record, move_direction)?;
        }
        let rollback = HistoryNavigationRollback {
            history_id,
            before: &record,
            working: &applied_record,
            applied: move_direction,
            rekeyed: plan.recreate_destination,
        };
        self.commit_navigation_history(history_id, direction, record_with_flags, rollback)?;
        self.restore_transfer_navigation_state(&record, &applied_record, &plan, direction)?;

        self.resync_scenes_after_transfer(
            record.source,
            applied_record.destination,
            match direction {
                HistoryDirection::Undo => applied_record.destination,
                HistoryDirection::Redo => applied_record.source,
            },
            &record
                .layers
                .iter()
                .map(|layer| layer.layer_id)
                .collect::<Vec<_>>(),
        );
        Ok(())
    }

    fn restore_transfer_navigation_state(
        &mut self,
        record: &TransferRecord,
        applied_record: &TransferRecord,
        plan: &TransferNavigationPlan,
        direction: HistoryDirection,
    ) -> Result<(), String> {
        let auto = record.auto_created_destination.as_ref();
        if direction == HistoryDirection::Undo {
            if let Some(created) = auto
                && !plan.retain_destination
            {
                self.retain_scene_frame_until_next_pass(record.destination);
                self.remove_auto_created_destination(Some(created), record.destination);
            }
            self.activate_scene(record.active_scene_before)?;
        } else {
            if plan.recreate_destination
                && let Some(created) = auto
            {
                self.workspace.layout = created.layout_with_destination;
                self.workspace.saved_split = Some(created.layout_with_destination);
            }
            self.activate_scene(applied_record.active_scene_after)?;
        }
        Ok(())
    }

    fn transfer_record_for_navigation(
        &self,
        history_id: u64,
        direction: HistoryDirection,
    ) -> Result<TransferRecord, String> {
        let record = self
            .workspace
            .history
            .borrow()
            .transfer_payload(history_id)
            .cloned()
            .ok_or_else(|| self.ui.locale.tr(message_id!("workspace-stale-target")))?;
        if self.workspace.input.capture().is_some() {
            return Err(self.ui.locale.tr(message_id!("workspace-wait-gesture")));
        }
        if self.loader.has_work_for(record.source) || self.loader.has_work_for(record.destination) {
            return Err(self.ui.locale.tr(message_id!("workspace-wait-load")));
        }
        self.ensure_transfer_ready(record.source)?;
        self.workspace
            .history
            .borrow()
            .validate_navigation(history_id, direction)
            .map_err(|error| navigation_error_text(error, &self.ui.locale))?;
        Ok(record)
    }

    fn stage_recreated_destination(
        &mut self,
        record: &TransferRecord,
        history_id: u64,
    ) -> Result<SceneSession, String> {
        let auto = record.auto_created_destination.as_ref().ok_or_else(|| {
            self.ui.locale.tr(message_id!(
                "workspace-transfer-destination-metadata-missing"
            ))
        })?;
        self.workspace
            .history
            .borrow()
            .validate_destination_rekey_preconditions(history_id, record.destination)
            .map_err(|error| navigation_error_text(error, &self.ui.locale))?;
        let new_key = self
            .workspace
            .ids
            .allocate_scene_key(record.destination.id)
            .map_err(|error| {
                self.ui.locale.tr_with(
                    message_id!("workspace-transfer-restore-failed"),
                    &[("detail", &error.to_string())],
                )
            })?;
        let scene = self
            .make_scene_session(new_key, auto.pane_id, auto.name.clone())
            .map_err(|error| {
                self.ui.locale.tr_with(
                    message_id!("workspace-transfer-restore-failed"),
                    &[("detail", &error)],
                )
            })?;
        self.workspace
            .history
            .borrow()
            .validate_destination_rekey(history_id, record.destination, new_key)
            .map_err(|error| navigation_error_text(error, &self.ui.locale))?;
        Ok(scene)
    }

    fn push_staged_destination(&mut self, scene: SceneSession) -> Result<(), String> {
        self.workspace.scenes.try_reserve(1).map_err(|error| {
            self.ui.locale.tr_with(
                message_id!("workspace-transfer-restore-failed"),
                &[("detail", &error.to_string())],
            )
        })?;
        self.workspace.scenes.push(scene);
        Ok(())
    }

    fn rekey_recreated_destination(
        &mut self,
        history_id: u64,
        record: &TransferRecord,
        applied_record: &TransferRecord,
        move_direction: MoveDirection,
    ) -> Result<(), String> {
        let rekey_result = {
            self.workspace.history.borrow_mut().replace_destination_key(
                history_id,
                record.destination,
                applied_record.destination,
            )
        };
        if let Err(error) = rekey_result {
            let rollback =
                self.apply_transfer_transaction(applied_record, move_direction.opposite());
            self.workspace
                .scenes
                .retain(|scene| scene.key != applied_record.destination);
            let detail = navigation_error_text(error, &self.ui.locale);
            let rollback = rollback.err().unwrap_or_else(|| {
                self.ui
                    .locale
                    .tr(message_id!("workspace-transfer-rollback-complete"))
            });
            return Err(self.ui.locale.tr_with(
                message_id!("workspace-transfer-rekey-failed"),
                &[("detail", &detail), ("rollback", &rollback)],
            ));
        }
        Ok(())
    }

    fn commit_navigation_history(
        &mut self,
        history_id: u64,
        direction: HistoryDirection,
        record_with_flags: TransferRecord,
        rollback: HistoryNavigationRollback<'_>,
    ) -> Result<(), String> {
        let history_updated = self
            .workspace
            .history
            .borrow_mut()
            .update_transfer_record(history_id, |stored| *stored = record_with_flags);
        if !history_updated {
            self.rollback_history_navigation(rollback);
            return Err(self
                .ui
                .locale
                .tr(message_id!("workspace-transfer-history-changed")));
        }
        let navigation_commit = self
            .workspace
            .history
            .borrow_mut()
            .commit_navigation(history_id, direction);
        if let Err(error) = navigation_commit {
            self.rollback_history_navigation(rollback);
            return Err(navigation_error_text(error, &self.ui.locale));
        }
        Ok(())
    }

    fn plan_transfer_navigation(
        &self,
        record: &TransferRecord,
        history_id: u64,
        direction: HistoryDirection,
    ) -> Result<TransferNavigationPlan, String> {
        let auto = record.auto_created_destination.as_ref();
        let has_other_destination_history = self
            .workspace
            .history
            .borrow()
            .has_other_commands_for_scene(record.destination, history_id);
        let should_retain_destination = if direction == HistoryDirection::Undo {
            auto.is_some_and(|created| {
                has_other_destination_history
                    || self
                        .workspace
                        .scenes
                        .iter()
                        .find(|scene| scene.key == record.destination)
                        .is_some_and(|scene| {
                            auto_created_destination_was_touched(scene, created, record)
                        })
            })
        } else {
            true
        };

        let recreate_destination = direction == HistoryDirection::Redo
            && auto.is_some_and(|created| !created.retained_after_undo)
            && self
                .workspace
                .scenes
                .iter()
                .all(|scene| scene.key != record.destination);

        if recreate_destination && self.workspace.scenes.len() >= 2 {
            return Err(self.ui.locale.tr(message_id!("workspace-two-scene-limit")));
        }

        if !recreate_destination {
            self.ensure_transfer_ready(record.destination)?;
        }

        Ok(TransferNavigationPlan {
            retain_destination: should_retain_destination,
            recreate_destination,
        })
    }

    fn rollback_history_navigation(&mut self, rollback: HistoryNavigationRollback<'_>) {
        // Rollback is best effort; the caller reports the original navigation error.
        let _ = self.apply_transfer_transaction(rollback.working, rollback.applied.opposite());
        if rollback.rekeyed {
            // A failed rollback rekey only leaves the old record unchanged.
            let _ = self.workspace.history.borrow_mut().replace_destination_key(
                rollback.history_id,
                rollback.working.destination,
                rollback.before.destination,
            );
            self.workspace
                .scenes
                .retain(|scene| scene.key != rollback.working.destination);
        }
        self.workspace
            .history
            .borrow_mut()
            .update_transfer_record(rollback.history_id, |stored| {
                *stored = rollback.before.clone();
            });
    }
}

fn auto_created_destination_was_touched(
    scene: &SceneSession,
    created: &AutoCreatedDestination,
    record: &TransferRecord,
) -> bool {
    if scene.preserve_on_transfer_undo || scene.name != created.name {
        return true;
    }
    let moved = record
        .layers
        .iter()
        .map(|item| item.layer_id)
        .collect::<BTreeSet<_>>();
    let mut recorded_paths = record
        .layers
        .iter()
        .map(|item| {
            (
                item.destination_index,
                item.source_path.clone().unwrap_or_default(),
            )
        })
        .collect::<Vec<_>>();
    recorded_paths.sort_by_key(|(index, _)| *index);
    let recorded_paths = recorded_paths
        .into_iter()
        .map(|(_, path)| path)
        .collect::<Vec<_>>();
    scene.document.scene.as_deref().is_some_and(|live| {
        live.meshes()
            .iter()
            .any(|layer| !moved.contains(&layer.id()))
    }) || scene
        .document
        .unsaved_edit_layer_ids
        .iter()
        .any(|layer_id| !moved.contains(layer_id))
        || scene
            .document
            .hidden_layer_stack
            .iter()
            .any(|layer_id| !moved.contains(layer_id))
        || scene
            .document
            .translucent_layer_restore
            .keys()
            .any(|layer_id| !moved.contains(layer_id))
        || scene.document.current_paths != recorded_paths
}

fn navigation_error_text(error: HistoryNavigateError, locale: &LocaleManager) -> String {
    match error {
        HistoryNavigateError::EditSessionActive(_) => locale.tr(message_id!("workspace-wait-edit")),
        HistoryNavigateError::SceneClosed(_) | HistoryNavigateError::UnknownCommand(_) => {
            locale.tr(message_id!("workspace-stale-target"))
        }
        HistoryNavigateError::CommandNotAtHead(_) => {
            locale.tr(message_id!("workspace-history-order"))
        }
    }
}

fn navigation_move_direction(direction: HistoryDirection) -> MoveDirection {
    match direction {
        HistoryDirection::Undo => MoveDirection::Undo,
        HistoryDirection::Redo => MoveDirection::Redo,
    }
}
