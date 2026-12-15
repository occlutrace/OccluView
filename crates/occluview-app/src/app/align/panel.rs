//! The Align Scans panel frame: draw the windows, apply their settings and commands, and
//! run the fit, measure, swap, history and Done actions.

use eframe::egui;
use occluview_align::Confidence;

use super::super::SceneContext;
use crate::align::panel::brush::{self, BrushPanelAction, BrushPanelView};
use crate::align::panel::roles::AlignRoles;
use crate::align::panel::{show, AlignPanelAction, AlignPanelView, AlignTab};
use crate::align::settings::fit_inputs_changed;
use crate::align::worker::AlignWorker;
use crate::i18n::message_id;

fn heatmap_is_authorized(tab: AlignTab, fit_ready: bool) -> bool {
    tab == AlignTab::Automatically && fit_ready
}

fn action_for_tab(
    action: Option<AlignPanelAction>,
    tab_changed: bool,
) -> Option<AlignPanelAction> {
    (!tab_changed).then_some(action).flatten()
}

fn worker_needs_poll(worker: Option<&AlignWorker>) -> bool {
    worker.is_some_and(|worker| worker.is_busy() || worker.has_pending_output())
}

impl SceneContext<'_> {
    /// A stationary right-click removes the last pending point or pair; returns whether it
    /// consumed the click.
    pub(super) fn handle_align_undo_click(
        &mut self,
        response: &egui::Response,
        ctx: &egui::Context,
    ) -> bool {
        let (pressed, down, motion) = ctx.input(|input| {
            (
                input.pointer.button_pressed(egui::PointerButton::Secondary),
                input.pointer.button_down(egui::PointerButton::Secondary),
                input.pointer.motion().unwrap_or(input.pointer.delta()),
            )
        });
        // Track the gesture here too: a consumed click never reaches the camera path.
        if pressed {
            self.scene_ui.viewport_secondary_gesture_moved_since_press = false;
        }
        if down && motion.length_sq() > f32::EPSILON {
            self.scene_ui.viewport_secondary_gesture_moved_since_press = true;
        }
        if !response.secondary_clicked()
            || self.scene_ui.viewport_secondary_gesture_moved_since_press
        {
            return false;
        }
        if !self.undo_align_arrow() {
            return false;
        }
        ctx.request_repaint();
        true
    }

    /// Draw the panel and the Brush tool window, then run what they asked for.
    // Capture, render, apply: another order submits stale settings.
    #[expect(clippy::too_many_lines, reason = "One frame captures, renders, and applies the panel and brush actions in order.")]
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
        let previous_settings = self.tools.align.settings;
        let mut settings = previous_settings;
        let mut constraint = self.tools.align.constraint;
        let mut brush = self.tools.align.brush;
        let mut tab = self.tools.align.tab;
        let mut brush_armed = brush.is_armed();
        let brush_was_armed = brush_armed;
        let mut drop_pending = false;
        let moved = self.align_session_moved();
        let roles = self.align_roles();
        let action = show(
            ctx,
            viewport_rect,
            egui::Id::new(self.scene_key),
            AlignPanelView {
                tool: &self.tools.align.tool,
                layer_count: self
                    .document
                    .scene
                    .as_ref()
                    .map_or(0, |scene| scene.meshes().len()),
                settings: &mut settings,
                status: self.tools.align.status.as_deref(),
                fit_unsure: self.tools.align.fitted.as_ref().is_some_and(|fitted| {
                    matches!(
                        fitted.confidence,
                        Confidence::Ambiguous | Confidence::Weak
                    )
                }),
                fit_ready: heatmap_is_authorized(
                    self.tools.align.tab,
                    self.alignment_measurement_ready(),
                ),
                roles: roles.clone(),
                busy,
                worker_failed,
                moved,
                can_undo: self.document.edit_mode.undo_layer_id().is_some(),
                can_redo: self.document.edit_mode.redo_layer_id().is_some(),
                constraint: &mut constraint,
                excluding: &mut brush_armed,
                drop_pending: &mut drop_pending,
                tab: &mut tab,
            },
            &self.ui.locale,
        );

        let mut mask_command = None;
        if brush_armed {
            match brush::show(
                ctx,
                egui::Id::new(self.scene_key),
                BrushPanelView {
                    viewport_rect,
                    brush: &mut brush,
                    roles: roles.as_ref(),
                    enabled: !busy,
                    locale: &self.ui.locale,
                },
            ) {
                Some(BrushPanelAction::Mask(command)) => {
                    mask_command = Some(command);
                }
                Some(BrushPanelAction::Close) => brush_armed = false,
                None => {}
            }
        }
        brush.set_armed(brush_armed);

        if drop_pending {
            self.tools.align.tool.back();
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-half-dropped")),
            );
        }
        self.tools.align.settings = settings;
        self.tools.align.constraint = constraint;
        self.tools.align.brush = brush;
        if fit_inputs_changed(previous_settings, settings) {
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
        let tab_changed = self.tools.align.tab != tab;
        self.tools.align.tab = tab;
        if brush_was_armed != brush_armed {
            self.refresh_marks_overlay();
        }
        if tab_changed {
            self.settle_align_tab_change();
        }
        if let Some(command) = mask_command {
            self.apply_align_mask_command(command);
        }

        match action_for_tab(action, tab_changed) {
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
        Some(AlignRoles {
            moving: self.layer_display_name(self.tools.align.tool.moving_layer()?)?,
            fixed: self.layer_display_name(self.tools.align.tool.fixed_layer()?)?,
            implied: self.tools.align.tool.roles_are_implied(),
        })
    }

    /// Turn the pair around and drop the fit that described the old direction.
    fn swap_align_roles(&mut self) {
        if !self.tools.align.tool.swap_roles() {
            return;
        }
        self.adopt_swapped_roles(
            self.ui
                .locale
                .tr(message_id!("align-status-turned")),
        );
        let named = self.align_roles().map_or_else(
            || {
                self.ui
                    .locale
                    .tr(message_id!("align-status-turned"))
            },
            |roles| {
                self.ui.locale.tr_with(
                    message_id!("align-roles-swapped"),
                    &[
                        ("moving", roles.moving.as_str()),
                        ("fixed", roles.fixed.as_str()),
                    ],
                )
            },
        );
        self.tools.align.status = Some(named);
    }

    /// Apply a moving-to-fixed swap: markings and brush follow the surface, and the old
    /// fit is dropped.
    pub(super) fn adopt_swapped_roles(&mut self, reason: String) {
        self.tools.align.markings.swap_sides();
        self.tools.align.brush.swap_target();
        self.forget_align_fit(&reason);
    }

    fn clear_align_pair(&mut self) {
        self.tools.align.tool.clear();
        self.clear_align_mask();
        self.tools.align.brush.reset_target();
        self.forget_align_fit(
            &self
                .ui
                .locale
                .tr(message_id!("align-status-cleared")),
        );
        self.tools.align.status = Some(
            self.ui
                .locale
                .tr(message_id!("align-status-click-moving")),
        );
    }

    /// Drop the half-placed point, else the last whole arrow.
    fn undo_align_arrow(&mut self) -> bool {
        if !self.tools.align.tool.back() {
            return false;
        }
        self.abandon_align_jobs();
        self.tools.align.rejected.clear();
        self.tools.align.status = Some(match self.tools.align.tool.pairs().len() {
            0 if self.tools.align.tool.pending().is_none() => self
                .ui
                .locale
                .tr(message_id!("align-status-click-alternate")),
            remaining => self.ui.locale.tr_plural(
                message_id!("align-arrow-removed"),
                &[],
                &[("n", remaining)],
            ),
        });
        true
    }
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
