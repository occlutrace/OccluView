//! Workspace commands, document lifetime transitions, and the Scenes toolbar menu.

use std::time::Duration;

use eframe::egui;
use thiserror::Error;

use occluview_core::SceneMeshId;

use crate::i18n::{LocaleManager, message_id};
use crate::ui::icons::AppIcon;
use crate::ui::theme::{ThemeTokens, metrics, panel_shadow};
use crate::ui::toolbar_toggle::{ToolbarToggle, toolbar_toggle};

use super::guard_dialog::{GuardDialogAction, GuardDialogSpec, show_guard_dialog};
use super::layer_export::SaveEditedLayersOutcome;
use super::workspace::commands::{LayerIds, SplitSide, TransferDestination, WorkspaceCommand};
use super::workspace::history::HistoryDirection;
use super::workspace::id::{PaneId, SceneKey};
use super::workspace::input::InputArbiter;
use super::workspace::layout::WorkspaceLayout;
use super::workspace::state::{CloseRequest, SceneSession};
use super::{OccluViewApp, SceneContext};

/// Poll delay while a close guard waits for live edits to settle.
const SAVE_RETRY_DELAY: Duration = Duration::from_millis(50);

/// Popup corner radius and inner padding, in egui points.
const POPUP_CORNER_RADIUS: u8 = 6;
const POPUP_INNER_MARGIN: i8 = 6;
/// Width of the scene switcher popup, in points.
const SCENES_POPUP_WIDTH: f32 = 184.0;
/// Minimum size of one scene menu item, in points.
const SCENE_MENU_WIDTH: f32 = 172.0;
/// Height of one scene menu entry in points.
const SCENE_MENU_HEIGHT: f32 = 26.0;

/// Why a workspace scene creation command failed.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub(in crate::app) enum WorkspaceCommandError {
    /// The existing viewport mutex was poisoned.
    #[error("{detail}")]
    ViewportLock {
        /// Poison error text.
        detail: String,
    },
    /// The renderer could not create a peer for the new viewport.
    #[error("{detail}")]
    ViewportPeer {
        /// Renderer error text.
        detail: String,
    },
    /// The workspace already has the two-scene maximum.
    #[error("the workspace supports two scenes")]
    TwoSceneLimit,
    /// A scene session could not be created.
    #[error("could not create a scene: {detail}")]
    SceneCreateFailed {
        /// Underlying scene session failure text.
        detail: String,
    },
    /// The new scene would overlap an existing viewport.
    #[error("the new scene needs a separate viewport")]
    SeparateViewport,
}

impl OccluViewApp {
    /// Build a session for `key` in `pane`, adding a peer to the first live viewport and
    /// seeding its sculpt brush.
    pub(in crate::app) fn make_scene_session(
        &self,
        key: SceneKey,
        pane: PaneId,
        name: String,
    ) -> Result<SceneSession, WorkspaceCommandError> {
        let viewport = self
            .workspace
            .scenes
            .iter()
            .find_map(|scene| scene.render.live_viewport.as_ref());
        let peer = match viewport {
            Some(viewport) => Some(
                viewport
                    .lock()
                    .map_err(|error| WorkspaceCommandError::ViewportLock {
                        detail: error.to_string(),
                    })?
                    .new_peer()
                    .map_err(|error| WorkspaceCommandError::ViewportPeer {
                        detail: error.to_string(),
                    })?,
            ),
            None => None,
        };
        self.seed_scene_brush(key);
        tracing::debug!(
            scene_id = key.id.get(),
            scene_epoch = key.epoch.get(),
            pane_id = pane.get(),
            "scene created"
        );
        Ok(SceneSession::new(
            key,
            pane,
            name,
            peer,
            &self.workspace.history,
        ))
    }

    fn seed_scene_brush(&self, key: SceneKey) {
        let mut settings = self.persistence.settings.clone();
        super::state::restore_sculpt_preferences(&self.ui.repaint_ctx, key, &mut settings);
    }

    /// Set the status message of the open scene with `key`.
    pub(in crate::app) fn workspace_status(&mut self, key: SceneKey, message: String) {
        if let Some(scene) = self
            .workspace
            .scenes
            .iter_mut()
            .find(|scene| scene.key == key)
        {
            scene.presentation.status_message = Some(message);
        }
    }

    /// Apply queued workspace commands in order after a render-preference change
    /// invalidates every scene; a command dialog runs only `RetryGraphics`, dropping others.
    pub(super) fn apply_workspace_commands(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.ui.render_preferences_changed) {
            for scene in &mut self.workspace.scenes {
                scene.render.invalidation.request_redraw();
            }
            ctx.request_repaint();
        }
        let had_commands = !self.workspace.commands.is_empty();
        while let Some(command) = self.workspace.commands.pop_front() {
            if self.ui.command_dialog_open() && !matches!(command, WorkspaceCommand::RetryGraphics)
            {
                continue;
            }
            let result = match command {
                WorkspaceCommand::RetryGraphics => {
                    for key in self.workspace.keys() {
                        if let Some(mut scene) = self.scene_context(key) {
                            scene.retry_gpu_after_fault(ctx);
                        }
                    }
                    Ok(())
                }
                WorkspaceCommand::Activate(target) => {
                    if self
                        .workspace
                        .scenes
                        .iter()
                        .any(|scene| scene.target() == target)
                    {
                        self.workspace.input.request_activation(target);
                        if matches!(self.workspace.layout, WorkspaceLayout::Single { .. }) {
                            self.workspace.layout =
                                WorkspaceLayout::single(self.workspace.input.active().pane);
                        }
                    }
                    Ok(())
                }
                WorkspaceCommand::CreateScene {
                    anchor,
                    scene,
                    pane,
                    side,
                } => self
                    .create_workspace_scene(anchor, scene, pane, side)
                    .map_err(|error| workspace_command_error_text(&error, &self.ui.locale)),
                WorkspaceCommand::SetLayout(layout) => {
                    self.apply_workspace_layout(layout);
                    Ok(())
                }
                WorkspaceCommand::CloseScene { scene } => {
                    self.request_scene_close(scene);
                    Ok(())
                }
                WorkspaceCommand::Transfer {
                    source,
                    destination,
                    layers,
                } => self
                    .transfer_layers(source, destination, layers)
                    .map_err(|error| self.transfer_error_status(&error)),
                WorkspaceCommand::Undo { scene } => self
                    .navigate_workspace_history(scene, HistoryDirection::Undo)
                    .map_err(|error| self.transfer_error_status(&error)),
                WorkspaceCommand::Redo { scene } => self
                    .navigate_workspace_history(scene, HistoryDirection::Redo)
                    .map_err(|error| self.transfer_error_status(&error)),
            };
            if let Err(error) = result
                && let Some(scene) = self.workspace.scene(self.workspace.active_id())
            {
                self.workspace_status(scene.key, error);
            }
        }
        if had_commands {
            ctx.request_repaint();
        }
    }

    /// Apply a layout whose panes all exist and differ when split, remembering the
    /// split for a later single view and marking every scene for transfer-undo preservation.
    fn apply_workspace_layout(&mut self, layout: WorkspaceLayout) {
        let valid = match layout {
            WorkspaceLayout::Single { pane } => {
                self.workspace.scenes.iter().any(|scene| scene.pane == pane)
            }
            WorkspaceLayout::SideBySide { left, right, .. } => {
                left != right
                    && [left, right].iter().all(|pane| {
                        self.workspace
                            .scenes
                            .iter()
                            .any(|scene| scene.pane == *pane)
                    })
            }
        };
        if !valid {
            return;
        }
        if matches!(layout, WorkspaceLayout::SideBySide { .. }) {
            self.workspace.saved_split = Some(layout);
        } else if matches!(self.workspace.layout, WorkspaceLayout::SideBySide { .. }) {
            self.workspace.saved_split = Some(self.workspace.layout);
        }
        self.workspace.layout = layout;
        for scene in &mut self.workspace.scenes {
            scene.preserve_on_transfer_undo = true;
        }
    }

    fn create_workspace_scene(
        &mut self,
        anchor: SceneKey,
        key: SceneKey,
        pane: PaneId,
        side: SplitSide,
    ) -> Result<(), WorkspaceCommandError> {
        if self.workspace.scenes.len() >= 2 {
            return Err(WorkspaceCommandError::TwoSceneLimit);
        }
        let Some(anchor_pane) = self
            .workspace
            .scenes
            .iter()
            .find(|scene| scene.key == anchor)
            .map(|scene| scene.pane)
        else {
            return Ok(());
        };
        let name = self.ui.locale.tr_with(
            message_id!("workspace-scene-name"),
            &[("number", &key.id.get().to_string())],
        );
        let scene = self.make_scene_session(key, pane, name).map_err(|error| {
            WorkspaceCommandError::SceneCreateFailed {
                detail: error.to_string(),
            }
        })?;
        let target = scene.target();
        let (left, right) = match side {
            SplitSide::Left => (pane, anchor_pane),
            SplitSide::Right => (anchor_pane, pane),
        };
        let layout = WorkspaceLayout::side_by_side(left, right, 0.5)
            .map_err(|_| WorkspaceCommandError::SeparateViewport)?;
        self.workspace.scenes.push(scene);
        self.workspace.layout = layout;
        self.workspace.saved_split = Some(self.workspace.layout);
        self.workspace.input.request_activation(target);
        Ok(())
    }

    fn scene_needs_close_guard(&mut self, key: SceneKey) -> bool {
        self.scene_context(key)
            .is_some_and(|scene| scene.document.close_needs_guard() || scene.sculpt_has_live_work())
    }

    fn request_scene_close(&mut self, key: SceneKey) {
        let needs_guard = self.scene_needs_close_guard(key);
        if needs_guard {
            self.workspace.close_request = Some(CloseRequest::Scene(key));
            self.ui.close_guard_open = true;
        } else {
            self.close_workspace_scene(key);
        }
    }

    /// Keep the closing pane's texture alive until the next frame starts.
    pub(in crate::app) fn retain_scene_frame_until_next_pass(&mut self, key: SceneKey) {
        if let Some(texture) = self
            .workspace
            .scenes
            .iter()
            .find(|scene| scene.key == key)
            .and_then(|scene| scene.render.rendered.as_ref())
            .map(|frame| frame.texture.clone())
        {
            self.workspace.retired_frame_textures.push(texture);
        }
    }

    fn close_workspace_scene(&mut self, key: SceneKey) {
        let Some(index) = self
            .workspace
            .scenes
            .iter()
            .position(|scene| scene.key == key)
        else {
            return;
        };
        // Reserve replacement identities before retiring the last live document.
        let replacement = if self.workspace.scenes.len() == 1 {
            let Ok(new_key) = self.workspace.ids.allocate_scene() else {
                return;
            };
            let Ok(new_pane) = self.workspace.ids.allocate_pane_id() else {
                return;
            };
            Some((new_key, new_pane))
        } else {
            None
        };
        let cancelled_import = self.loader.has_work_for(key);
        self.workspace.history.borrow_mut().close_scope(Some(key));
        self.retain_scene_frame_until_next_pass(key);
        let old = self.workspace.scenes.remove(index);
        if let Some((new_key, new_pane)) = replacement {
            self.seed_scene_brush(new_key);
            if let Some(viewport) = old.render.live_viewport.as_ref()
                && let Ok(mut locked) = viewport.lock()
            {
                locked.clear();
            }
            let name = self.ui.locale.tr_with(
                message_id!("workspace-scene-name"),
                &[("number", &new_key.id.get().to_string())],
            );
            self.workspace.scenes.push(SceneSession::new(
                new_key,
                new_pane,
                name,
                old.render.live_viewport.clone(),
                &self.workspace.history,
            ));
        }
        if let Some(survivor) = self.workspace.scenes.first() {
            self.workspace.input = InputArbiter::new(survivor.target());
            self.workspace.layout = WorkspaceLayout::single(survivor.pane);
        }
        self.workspace.saved_split = None;
        self.workspace.layer_drag = None;
        self.workspace.scene_tab_rects.clear();
        self.workspace.scene_create_rect = None;
        self.loader.reap_retired(&self.workspace.keys());
        if cancelled_import {
            let message = self.ui.locale.tr(message_id!("workspace-import-cancelled"));
            self.workspace_status(self.workspace.input.active().scene, message);
        }
        if self
            .ui
            .pending_replace_open
            .as_ref()
            .is_some_and(|pending| pending.scene_key == key)
        {
            self.ui.pending_replace_open = None;
        }
    }

    /// Cancel an unconfirmed window close and open the guard when any scene has unsaved
    /// edits or live sculpt work.
    pub(super) fn intercept_workspace_close(&mut self, ctx: &egui::Context) {
        if self.ui.close_confirmed || !ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        let mut needs_guard = false;
        for key in self.workspace.keys() {
            needs_guard |= self.scene_needs_close_guard(key);
        }
        if needs_guard {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.workspace.close_request = Some(CloseRequest::Window);
            self.ui.close_guard_open = true;
        }
    }

    /// Show the pending close guard; Save retries while edits are busy and closes after
    /// every requested scene saves.
    pub(super) fn show_workspace_close_guard(&mut self, ctx: &egui::Context) {
        let Some(request) = self.workspace.close_request.clone() else {
            return;
        };
        let keys = match request {
            CloseRequest::Window => self.workspace.keys(),
            CloseRequest::Scene(key) => vec![key],
        };
        let names = self
            .workspace
            .scenes
            .iter()
            .filter(|scene| keys.contains(&scene.key))
            .map(|scene| scene.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let title = self.ui.locale.tr(message_id!("workspace-close-title"));
        let headline = self.ui.locale.tr_with(
            message_id!("workspace-close-question"),
            &[("scenes", &names)],
        );
        let detail = self.ui.locale.tr(message_id!("workspace-close-detail"));
        let discard = self.ui.locale.tr(message_id!("workspace-discard-close"));
        let response = show_guard_dialog(
            ctx,
            &self.ui.locale,
            GuardDialogSpec {
                id: "workspace-close-guard",
                title: &title,
                headline: &headline,
                note: None,
                detail: &detail,
                destructive_label: &discard,
            },
        );
        if response.action == Some(GuardDialogAction::Save) {
            self.workspace.save_before_close_pending = true;
        }
        let action = response.action.or_else(|| {
            self.workspace
                .save_before_close_pending
                .then_some(GuardDialogAction::Save)
        });
        match action {
            Some(GuardDialogAction::Cancel) => {
                self.workspace.save_before_close_pending = false;
                self.workspace.close_request = None;
                self.ui.close_guard_open = false;
            }
            Some(GuardDialogAction::Save) => {
                for key in keys {
                    let Some(mut scene) = self.scene_context(key) else {
                        continue;
                    };
                    if scene.document.edit_mode.is_busy() || scene.sculpt_has_live_work() {
                        ctx.request_repaint_after(SAVE_RETRY_DELAY);
                        return;
                    }
                    if matches!(
                        scene.save_edited_layers_flow(),
                        SaveEditedLayersOutcome::Aborted
                    ) {
                        self.workspace.save_before_close_pending = false;
                        return;
                    }
                }
                self.finish_workspace_close(request, ctx);
            }
            Some(GuardDialogAction::Destructive) => self.finish_workspace_close(request, ctx),
            None => {}
        }
    }

    fn finish_workspace_close(&mut self, request: CloseRequest, ctx: &egui::Context) {
        self.workspace.close_request = None;
        self.workspace.save_before_close_pending = false;
        self.ui.close_guard_open = false;
        match request {
            CloseRequest::Scene(key) => self.close_workspace_scene(key),
            CloseRequest::Window => {
                self.ui.close_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

impl SceneContext<'_> {
    fn allocate_scene_identity(&mut self) -> Option<(SceneKey, PaneId)> {
        let scene = self.ids.allocate_scene().ok()?;
        let pane = self.ids.allocate_pane_id().ok()?;
        Some((scene, pane))
    }

    /// Queue a new scene beside this one; stops at the two-scene limit or when an
    /// identity cannot be allocated.
    pub(super) fn queue_new_scene(&mut self, side: SplitSide) {
        if self.scene_summaries.len() >= 2 {
            return;
        }
        let Some((scene, pane)) = self.allocate_scene_identity() else {
            return;
        };
        self.commands.push_back(WorkspaceCommand::CreateScene {
            anchor: self.scene_key,
            scene,
            pane,
            side,
        });
    }

    /// Queue moving one layer to `destination`, or to a new scene beside this one
    /// when none is chosen; creating a scene stops at the two-scene limit or when
    /// an identity cannot be allocated.
    pub(super) fn queue_transfer(&mut self, layer: SceneMeshId, destination: Option<SceneKey>) {
        self.queue_layers_transfer(LayerIds::one(layer), destination);
    }

    fn queue_layers_transfer(&mut self, layers: LayerIds, destination: Option<SceneKey>) {
        let destination = if let Some(scene) = destination {
            TransferDestination::Existing(scene)
        } else {
            if self.scene_summaries.len() >= 2 {
                return;
            }
            let Some((scene, pane)) = self.allocate_scene_identity() else {
                return;
            };
            TransferDestination::CreateBeside {
                scene,
                pane,
                side: SplitSide::Right,
            }
        };
        self.commands.push_back(WorkspaceCommand::Transfer {
            source: self.scene_key,
            destination,
            layers,
        });
    }

    /// Scenes toolbar toggle and its menu: new scene, close scene.
    pub(super) fn show_scenes_menu(&mut self, ui: &mut egui::Ui, compact: bool) {
        let label = self.ui.locale.tr(message_id!("workspace-scenes"));
        let trigger = toolbar_toggle(
            ui,
            ToolbarToggle::new(
                AppIcon::SplitView,
                &label,
                true,
                egui::Popup::is_id_open(ui.ctx(), scenes_popup_id()),
                &label,
            )
            .compact(compact),
        );

        let new_scene = self.ui.locale.tr(message_id!("workspace-scene-new"));
        let close_scene = self.ui.locale.tr(message_id!("workspace-close"));
        let can_create = self.scene_summaries.len() < 2;
        let can_close = self.scene_summaries.len() > 1;
        let mut create = false;
        let mut close = false;
        egui::Popup::from_toggle_button_response(&trigger)
            .id(scenes_popup_id())
            .sense(crate::ui::theme::SURFACE_SENSE)
            .align(egui::RectAlign::BOTTOM_START)
            .align_alternatives(&[])
            .gap(metrics::SPACE_XS)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .frame(
                egui::Frame::new()
                    .fill(ThemeTokens::from_ui(ui).panel_fill())
                    .stroke(egui::Stroke::new(
                        1.0,
                        ThemeTokens::from_ui(ui).panel_stroke(),
                    ))
                    .corner_radius(POPUP_CORNER_RADIUS)
                    .shadow(panel_shadow())
                    .inner_margin(egui::Margin::same(POPUP_INNER_MARGIN)),
            )
            .show(|ui| {
                ui.set_width(SCENES_POPUP_WIDTH);
                ui.spacing_mut().item_spacing.y = metrics::SPACE_2XS;
                if ui
                    .add_enabled(can_create, scene_menu_item(&new_scene))
                    .clicked()
                {
                    create = true;
                }
                if ui
                    .add_enabled(can_close, scene_menu_item(&close_scene))
                    .clicked()
                {
                    close = true;
                }
            });
        if create {
            self.queue_new_scene(SplitSide::Right);
        }
        if close {
            self.commands.push_back(WorkspaceCommand::CloseScene {
                scene: self.scene_key,
            });
        }
    }
}

fn scenes_popup_id() -> egui::Id {
    egui::Id::new("workspace-scenes-popup")
}

fn scene_menu_item(label: &str) -> egui::Button<'_> {
    egui::Button::new(label).min_size(egui::vec2(SCENE_MENU_WIDTH, SCENE_MENU_HEIGHT))
}

fn workspace_command_error_text(error: &WorkspaceCommandError, locale: &LocaleManager) -> String {
    match error {
        WorkspaceCommandError::ViewportLock { detail }
        | WorkspaceCommandError::ViewportPeer { detail }
        | WorkspaceCommandError::SceneCreateFailed { detail } => locale.tr_with(
            message_id!("workspace-scene-create-failed"),
            &[("detail", detail)],
        ),
        WorkspaceCommandError::TwoSceneLimit => locale.tr(message_id!("workspace-two-scene-limit")),
        WorkspaceCommandError::SeparateViewport => {
            locale.tr(message_id!("workspace-scene-separate-viewport"))
        }
    }
}

#[cfg(test)]
mod tests;
