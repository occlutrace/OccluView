//! Undo and redo across the workspace journal and transfer records.

use std::collections::BTreeSet;

use super::record::MoveDirection;
use crate::app::workspace::history::{
    AutoCreatedDestination, HistoryDirection, HistoryNavigateError, HistoryStepKind, TransferRecord,
};
use crate::app::workspace::id::SceneKey;
use crate::app::workspace::state::SceneSession;
use crate::app::OccluViewApp;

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
            return Err(self
                .ui
                .locale
                .tr(crate::i18n::message_id!("workspace-close-dialog")));
        }
        let step = self
            .workspace
            .history
            .borrow()
            .top_step(Some(scene_key), direction);
        let Some(step) = step else {
            let message = self.ui.locale.tr(match direction {
                HistoryDirection::Undo => crate::i18n::message_id!("undo-nothing"),
                HistoryDirection::Redo => crate::i18n::message_id!("redo-nothing"),
            });
            self.workspace_status(scene_key, message);
            return Ok(());
        };

        if step.kind != HistoryStepKind::Transfer {
            let ctx = self.ui.repaint_ctx.clone();
            let Some(mut scene) = self.scene_context(scene_key) else {
                return Err(self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("workspace-stale-target")));
            };
            if scene.tools.sculpt.is_busy()
                || scene.document.edit_mode.is_busy()
                || scene.document.edit_mode.has_active_session()
                || scene.tools.align.drag.is_some()
                || scene.document.unsaved_drag_pose
            {
                return Err(self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("workspace-wait-edit")));
            }
            scene.apply_history_navigation_now(direction == HistoryDirection::Redo, &ctx);
            return Ok(());
        }

        self.navigate_transfer_history(step.command_id, direction)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "undo and redo share one staged rollback path"
    )]
    fn navigate_transfer_history(
        &mut self,
        history_id: u64,
        direction: HistoryDirection,
    ) -> Result<(), String> {
        let record = self
            .workspace
            .history
            .borrow()
            .transfer_payload(history_id)
            .cloned()
            .ok_or_else(|| {
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("workspace-stale-target"))
            })?;
        if self.workspace.input.capture().is_some() {
            return Err(self
                .ui
                .locale
                .tr(crate::i18n::message_id!("workspace-wait-gesture")));
        }
        if self.loader.has_work_for(record.source) || self.loader.has_work_for(record.destination) {
            return Err(self
                .ui
                .locale
                .tr(crate::i18n::message_id!("workspace-wait-load")));
        }
        self.ensure_transfer_ready(record.source)?;

        self.workspace
            .history
            .borrow()
            .validate_navigation(history_id, direction)
            .map_err(|error| navigation_error_text(error, &self.ui.locale))?;

        let auto = record.auto_created_destination.as_ref();
        let plan = self.plan_transfer_navigation(&record, history_id, direction)?;

        let mut staged = if plan.recreate_destination {
            let auto =
                auto.ok_or_else(|| "The created destination metadata is unavailable.".to_owned())?;
            let new_key = self
                .workspace
                .ids
                .allocate_scene_key(record.destination.id)
                .map_err(|error| error.to_string())?;
            let scene = self.make_scene_session(new_key, auto.pane_id, auto.name.clone())?;
            self.workspace
                .history
                .borrow()
                .validate_destination_rekey(history_id, record.destination, new_key)
                .map_err(|error| navigation_error_text(error, &self.ui.locale))?;
            Some(scene)
        } else {
            None
        };

        if direction == HistoryDirection::Redo && !plan.recreate_destination {
            self.workspace
                .scenes
                .iter()
                .find(|scene| scene.key == record.destination)
                .ok_or_else(|| {
                    self.ui
                        .locale
                        .tr(crate::i18n::message_id!("workspace-stale-target"))
                })?;
        }

        let mut applied_record = record.clone();
        if let Some(scene) = staged.as_ref() {
            applied_record.destination = scene.key;
            applied_record.active_scene_after = scene.key;
        }

        if let Some(scene) = staged.take() {
            self.workspace
                .scenes
                .try_reserve(1)
                .map_err(|error| format!("Could not restore the destination scene: {error}"))?;
            self.workspace.scenes.push(scene);
        }

        let move_direction = match direction {
            HistoryDirection::Undo => MoveDirection::Undo,
            HistoryDirection::Redo => MoveDirection::Redo,
        };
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
            let rekey_result = {
                self.workspace
                    .history
                    .borrow_mut()
                    .replace_destination_key(
                        history_id,
                        record.destination,
                        applied_record.destination,
                    )
            };
            if let Err(error) = rekey_result {
                let rollback =
                    self.apply_transfer_transaction(&applied_record, move_direction.opposite());
                self.workspace
                    .scenes
                    .retain(|scene| scene.key != applied_record.destination);
                return Err(format!(
                    "{}; rollback: {}",
                    navigation_error_text(error, &self.ui.locale),
                    rollback.err().unwrap_or_else(|| "complete".to_owned())
                ));
            }
        }
        let history_updated = self
            .workspace
            .history
            .borrow_mut()
            .update_transfer_record(history_id, |stored| *stored = record_with_flags.clone());
        if !history_updated {
            self.rollback_history_navigation(HistoryNavigationRollback {
                history_id,
                before: &record,
                working: &applied_record,
                applied: move_direction,
                rekeyed: plan.recreate_destination,
            });
            return Err("The transfer history entry changed during navigation.".to_owned());
        }
        let navigation_commit = self
            .workspace
            .history
            .borrow_mut()
            .commit_navigation(history_id, direction);
        if let Err(error) = navigation_commit {
            self.rollback_history_navigation(HistoryNavigationRollback {
                history_id,
                before: &record,
                working: &applied_record,
                applied: move_direction,
                rekeyed: plan.recreate_destination,
            });
            return Err(navigation_error_text(error, &self.ui.locale));
        }

        if direction == HistoryDirection::Undo {
            if let Some(created) = auto {
                if !plan.retain_destination {
                    self.retain_scene_frame_until_next_pass(record.destination);
                    self.workspace
                        .scenes
                        .retain(|scene| scene.key != record.destination);
                    self.workspace.layout = created.previous_layout;
                    self.workspace.saved_split = created.previous_saved_split;
                    self.workspace.scene_tab_rects.clear();
                }
            }
            self.activate_scene(record.active_scene_before)?;
        } else {
            if plan.recreate_destination {
                if let Some(created) = auto {
                    self.workspace.layout = created.layout_with_destination;
                    self.workspace.saved_split = Some(created.layout_with_destination);
                }
            }
            self.activate_scene(applied_record.active_scene_after)?;
        }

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
                            auto_created_destination_was_touched(scene, created, &record)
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
            return Err(self
                .ui
                .locale
                .tr(crate::i18n::message_id!("workspace-two-scene-limit")));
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
        let _ = self.apply_transfer_transaction(rollback.working, rollback.applied.opposite());
        if rollback.rekeyed {
            let _ = self
                .workspace
                .history
                .borrow_mut()
                .replace_destination_key(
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

fn navigation_error_text(
    error: HistoryNavigateError,
    locale: &crate::i18n::LocaleManager,
) -> String {
    match error {
        HistoryNavigateError::EditSessionActive(_) => {
            locale.tr(crate::i18n::message_id!("workspace-wait-edit"))
        }
        HistoryNavigateError::SceneClosed(_) | HistoryNavigateError::UnknownCommand(_) => {
            locale.tr(crate::i18n::message_id!("workspace-stale-target"))
        }
        HistoryNavigateError::CommandNotAtHead(_) => {
            locale.tr(crate::i18n::message_id!("workspace-history-order"))
        }
    }
}
