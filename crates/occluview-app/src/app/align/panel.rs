//! The Align Scans panel frame: draw the windows, apply their settings and commands,
//! and run the panel actions.

use eframe::egui;
use occluview_align::Confidence;
use occluview_core::SceneMeshId;

use super::super::SceneContext;
use crate::align::brush::AlignBrush;
use crate::align::drag::DragConstraint;
use crate::align::markings::MaskCommand;
use crate::align::panel::brush::{self, BrushPanelAction, BrushPanelView};
use crate::align::panel::roles::AlignRoles;
use crate::align::panel::{
    AlignPanelAction, AlignPanelView, AlignTab, FitState, HistoryState, WorkerState, show,
};
use crate::align::settings::AlignSettings;
use crate::align::settings::fit_inputs_changed;
use crate::align::worker::AlignWorker;
use crate::i18n::message_id;

fn heatmap_is_authorized(tab: AlignTab, fit_ready: bool) -> bool {
    tab == AlignTab::Automatically && fit_ready
}

fn action_for_tab(action: Option<AlignPanelAction>, tab_changed: bool) -> Option<AlignPanelAction> {
    (!tab_changed).then_some(action).flatten()
}

fn worker_needs_poll(worker: Option<&AlignWorker>) -> bool {
    worker.is_some_and(|worker| worker.is_busy() || worker.has_pending_output())
}

fn align_fit_state(scene: &SceneContext<'_>) -> FitState {
    if !heatmap_is_authorized(scene.tools.align.tab, scene.alignment_measurement_ready()) {
        let on_points = scene.tools.align.tab == AlignTab::Automatically
            && scene.tools.align.seated_pairs == Some(scene.tools.align.tool.pairs().len());
        return if on_points {
            FitState::Seated
        } else {
            FitState::NotReady
        };
    }
    if scene
        .tools
        .align
        .fitted
        .as_ref()
        .is_some_and(|fitted| matches!(fitted.confidence, Confidence::Ambiguous | Confidence::Weak))
    {
        return FitState::Unsure;
    }
    FitState::Ready
}

struct AlignPanelStatus {
    busy: bool,
    worker_failed: bool,
    moved: bool,
    roles: Option<AlignRoles>,
}

struct AlignPanelEditState {
    previous_settings: AlignSettings,
    settings: AlignSettings,
    constraint: DragConstraint,
    brush: AlignBrush,
    tab: AlignTab,
    brush_armed: bool,
    brush_was_armed: bool,
    drop_pending: bool,
}

impl SceneContext<'_> {
    // Capture, render, apply: another order submits stale settings.
    pub(in crate::app) fn show_align_panel(
        &mut self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
    ) {
        let busy = self
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(AlignWorker::is_busy);
        if worker_needs_poll(self.tools.align.worker.as_ref()) {
            ctx.request_repaint();
        }
        let worker_failed = self
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(AlignWorker::has_failed);
        let moved = self.align_session_moved();
        let status = AlignPanelStatus {
            busy,
            worker_failed,
            moved,
            roles: self.align_roles(),
        };
        let brush_armed = self.tools.align.brush.is_armed();
        let mut state = AlignPanelEditState {
            previous_settings: self.tools.align.settings,
            settings: self.tools.align.settings,
            constraint: self.tools.align.constraint,
            brush: self.tools.align.brush,
            tab: self.tools.align.tab,
            brush_armed,
            brush_was_armed: brush_armed,
            drop_pending: false,
        };
        let (action, mask_command) =
            self.show_align_panel_window(ctx, viewport_rect, &mut state, &status);

        if state.drop_pending {
            self.tools.align.tool.back();
            self.tools.align.status =
                Some(self.ui.locale.tr(message_id!("align-status-half-dropped")));
        }
        self.tools.align.settings = state.settings;
        self.tools.align.constraint = state.constraint;
        self.tools.align.brush = state.brush;
        if fit_inputs_changed(state.previous_settings, state.settings) {
            // A moved input kills a running job's generation, so abandon it unconditionally.
            if self.tools.align.fitted.is_some() {
                self.forget_align_fit(
                    &self
                        .ui
                        .locale
                        .tr(message_id!("align-status-settings-changed")),
                );
            } else {
                self.abandon_align_jobs();
            }
        }
        let tab_changed = self.tools.align.tab != state.tab;
        self.tools.align.tab = state.tab;
        if state.brush_was_armed != state.brush_armed {
            self.refresh_marks_overlay();
        }
        if tab_changed {
            self.settle_align_tab_change();
        }
        if let Some(command) = mask_command {
            self.apply_align_mask_command(command);
        }
        self.apply_align_panel_action(ctx, action_for_tab(action, tab_changed));
    }

    fn show_align_panel_window(
        &self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
        state: &mut AlignPanelEditState,
        status: &AlignPanelStatus,
    ) -> (Option<AlignPanelAction>, Option<MaskCommand>) {
        let action = show(
            ctx,
            viewport_rect,
            egui::Id::new(self.scene_key),
            AlignPanelView {
                tool: &self.tools.align.tool,
                layer_count: self.align_layer_count(),
                settings: &mut state.settings,
                status: self.tools.align.status.as_deref(),
                fit: align_fit_state(self),
                roles: status.roles.clone(),
                worker: WorkerState {
                    busy: status.busy,
                    worker_failed: status.worker_failed,
                },
                history: HistoryState {
                    moved: status.moved,
                    can_undo: self.document.edit_mode.undo_layer_id().is_some(),
                    can_redo: self.document.edit_mode.redo_layer_id().is_some(),
                },
                constraint: &mut state.constraint,
                excluding: &mut state.brush_armed,
                drop_pending: &mut state.drop_pending,
                tab: &mut state.tab,
            },
            &self.ui.locale,
        );
        let mut mask_command = None;
        if state.brush_armed {
            mask_command = self.show_align_brush_window(ctx, viewport_rect, state, status);
        }
        state.brush.set_armed(state.brush_armed);
        (action, mask_command)
    }

    /// Rows of the Layers overlay, which the Align windows open clear of.
    fn align_layer_count(&self) -> usize {
        self.document
            .scene
            .as_ref()
            .map_or(0, |scene| scene.meshes().len())
    }

    fn show_align_brush_window(
        &self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
        state: &mut AlignPanelEditState,
        status: &AlignPanelStatus,
    ) -> Option<MaskCommand> {
        match brush::show(
            ctx,
            egui::Id::new(self.scene_key),
            BrushPanelView {
                viewport_rect,
                layer_count: self.align_layer_count(),
                brush: &mut state.brush,
                roles: status.roles.as_ref(),
                enabled: !status.busy,
                locale: &self.ui.locale,
            },
        ) {
            Some(BrushPanelAction::Mask(command)) => Some(command),
            Some(BrushPanelAction::Close) => {
                state.brush_armed = false;
                None
            }
            None => None,
        }
    }

    fn apply_align_panel_action(&mut self, ctx: &egui::Context, action: Option<AlignPanelAction>) {
        match action {
            Some(AlignPanelAction::Align) => self.run_align_fit(),
            Some(AlignPanelAction::Refine) => self.run_align_refine(),
            Some(AlignPanelAction::Measure) => self.run_align_measure(),
            Some(AlignPanelAction::HideMap) => {
                self.hide_align_map();
            }
            Some(AlignPanelAction::Back) => {
                self.undo_align_arrow();
            }
            Some(AlignPanelAction::SwapRoles) => self.swap_align_roles(),
            Some(AlignPanelAction::Clear) => self.clear_align_pair(),
            Some(AlignPanelAction::Undo) => {
                self.apply_history_navigation_now(false, ctx);
            }
            Some(AlignPanelAction::Redo) => {
                self.apply_history_navigation_now(true, ctx);
            }
            Some(AlignPanelAction::Cancel) => self.cancel_align_session(ctx),
            Some(AlignPanelAction::Done) => self.finish_align_session(ctx),
            None => {}
        }
    }

    /// The two layer names the role row shows; `None` until both roles resolve in the scene.
    pub(super) fn align_roles(&self) -> Option<AlignRoles> {
        let moving = self.tools.align.tool.moving_layer()?;
        let fixed = self.tools.align.tool.fixed_layer()?;
        Some(AlignRoles {
            moving: self.layer_display_name(moving)?,
            fixed: self.layer_display_name(fixed)?,
            implied: self.tools.align.tool.roles_are_implied(),
            moving_tint: self.layer_swatch(moving)?,
            fixed_tint: self.layer_swatch(fixed)?,
        })
    }

    /// The color the Layers overlay shows for `layer`.
    fn layer_swatch(&self, layer: SceneMeshId) -> Option<egui::Color32> {
        self.document
            .scene
            .as_ref()?
            .meshes()
            .iter()
            .find(|entry| entry.id() == layer)
            .map(|entry| crate::layers_overlay::color32_from_tint(entry.tint))
    }

    fn swap_align_roles(&mut self) {
        if !self.tools.align.tool.swap_roles() {
            return;
        }
        self.adopt_swapped_roles(self.ui.locale.tr(message_id!("align-status-turned")));
        self.tools.align.status = Some(self.ui.locale.tr(message_id!("align-status-turned")));
    }

    /// Apply a moving-to-fixed swap: markings and brush follow the surface, and the
    /// prior fit is dropped.
    pub(super) fn adopt_swapped_roles(&mut self, reason: String) {
        self.tools.align.markings.swap_sides();
        self.tools.align.brush.swap_target();
        self.forget_align_fit(&reason);
    }

    fn clear_align_pair(&mut self) {
        self.tools.align.tool.clear();
        self.clear_align_mask();
        self.tools.align.brush.reset_target();
        self.forget_align_fit(&self.ui.locale.tr(message_id!("align-status-cleared")));
        self.tools.align.status = None;
    }
}

#[cfg(test)]
mod tests;
