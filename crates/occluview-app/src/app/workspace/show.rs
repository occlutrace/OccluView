//! Workspace composition: which scenes are visible and how one frame is drawn.

use eframe::egui::{self, Rect, pos2};

use super::drop::dropped_paths;
use super::id::SceneKey;
use super::layout::{EffectiveLayout, LayoutConstraints, PaneRect};
use super::pane_geometry::{divider_rect, pane_header_rect, pane_is_visible};
use super::pointer::{VisiblePane, WorkspaceInputFrame};
use crate::app::OccluViewApp;
use crate::i18n::message_id;

/// Minimum workspace pane width in points.
const MIN_PANE_WIDTH: f32 = 320.0;

const LAYOUT_CONSTRAINTS: LayoutConstraints = LayoutConstraints {
    divider_width: crate::ui::theme::metrics::SPACE_M,
    minimum_pane_width: MIN_PANE_WIDTH,
};

struct WorkspaceFrame {
    effective: EffectiveLayout,
    panes: Vec<VisiblePane>,
    canvas_bounds: Rect,
    modal_open: bool,
    window_focused: bool,
}

impl OccluViewApp {
    /// Scenes with a visible viewport; hidden peers keep their invalidation pending.
    pub(in crate::app) fn visible_scene_keys(&self, ctx: &egui::Context) -> Vec<SceneKey> {
        let active_pane = self.workspace.input.active().pane;
        // The same frame the workspace lays its panes out in.
        let effective = self.workspace.layout.effective_rects(
            ctx.viewport_rect(),
            active_pane,
            LAYOUT_CONSTRAINTS,
        );
        self.workspace
            .scenes
            .iter()
            .filter(|scene| pane_is_visible(effective, scene.pane))
            .map(|scene| scene.key)
            .collect()
    }

    /// Draws the pane layout, routes this frame's pointer input, and repaints each visible scene.
    pub(in crate::app) fn show_workspace(&mut self, root_ui: &mut egui::Ui) {
        let ctx = root_ui.ctx().clone();
        self.ui.workspace_modal_open = self.workspace.pending_drop_dialog();
        if self.ui.modal_dialog_open() {
            if !dropped_paths(&ctx).is_empty() {
                let key = self.workspace.input.active().scene;
                let message = self.ui.locale.tr(message_id!("workspace-close-dialog"));
                self.workspace_status(key, message);
            }
        } else {
            self.collect_native_drops(&ctx);
        }
        self.ui.workspace_modal_open = self.workspace.pending_drop_dialog();
        self.workspace.scene_tab_rects.clear();
        self.workspace.scene_create_rect = None;

        egui::CentralPanel::no_frame().show(root_ui, |ui| {
            let modal_open = self.ui.modal_dialog_open();
            let window_focused = ctx.input(|input| input.focused);
            self.handle_workspace_escape(&ctx, modal_open);
            self.ensure_single_layout_matches_active();
            let frame = self.prepare_workspace_frame(ui, modal_open, window_focused);
            self.show_workspace_frame(ui, &frame);
        });

        self.show_workspace_dialogs(&ctx);
    }

    fn prepare_workspace_frame(
        &mut self,
        ui: &mut egui::Ui,
        modal_open: bool,
        window_focused: bool,
    ) -> WorkspaceFrame {
        let bounds = ui.max_rect();
        ui.painter().rect_filled(
            bounds,
            0.0,
            self.persistence.settings.viewport_background.srgb(),
        );
        let mut effective = self.workspace.layout.effective_rects(
            bounds,
            self.workspace.input.active().pane,
            LAYOUT_CONSTRAINTS,
        );
        let mut panes = self.visible_panes(effective);
        let canvas_bounds = Rect::from_min_max(
            pos2(bounds.left(), pane_header_rect(bounds).bottom()),
            bounds.max,
        );
        self.route_pointer_input(
            ui.ctx(),
            &WorkspaceInputFrame {
                central_layer: ui.layer_id(),
                panes: &panes,
                workspace_rect: canvas_bounds,
                divider_rect: divider_rect(effective),
                modal_open,
            },
        );
        if self.ensure_single_layout_matches_active() {
            effective = self.workspace.layout.effective_rects(
                bounds,
                self.workspace.input.active().pane,
                LAYOUT_CONSTRAINTS,
            );
            panes = self.visible_panes(effective);
        }
        WorkspaceFrame {
            effective,
            panes,
            canvas_bounds,
            modal_open,
            window_focused,
        }
    }

    fn show_workspace_frame(&mut self, ui: &mut egui::Ui, frame: &WorkspaceFrame) {
        let ctx = ui.ctx().clone();
        let input_frame = WorkspaceInputFrame {
            central_layer: ui.layer_id(),
            panes: &frame.panes,
            workspace_rect: frame.canvas_bounds,
            divider_rect: divider_rect(frame.effective),
            modal_open: frame.modal_open,
        };
        for pane in &frame.panes {
            self.show_pane_header(ui, pane, frame.effective, frame.modal_open);
        }

        let visible_keys: Vec<_> = frame.panes.iter().map(|pane| pane.key).collect();
        for scene in &mut self.workspace.scenes {
            if !visible_keys.contains(&scene.key) {
                scene.render.live_viewport_px = None;
            }
        }

        for pane in &frame.panes {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt(pane.pane)
                    .max_rect(pane.canvas),
                |ui| {
                    ui.set_clip_rect(pane.canvas);
                    if let Some(mut scene) = self.scene_context(pane.key) {
                        scene.input_allowed &= frame.window_focused && !frame.modal_open;
                        scene.show_pane(ui, pane.canvas, frame.canvas_bounds, &ctx);
                    }
                },
            );
        }

        // The Layers panel spans the whole work area but belongs to the active document.
        let layers_enabled = frame.window_focused && !self.ui.command_dialog_open();
        ui.add_enabled_ui(layers_enabled, |ui| {
            if let Some(mut scene) = self.active_context() {
                scene.workspace_rect = Some(frame.canvas_bounds);
                scene.input_allowed &= frame.window_focused && !frame.modal_open;
                scene.show_layers_overlay(ui, frame.canvas_bounds, &ctx);
            }
        });

        self.show_divider(ui, frame.effective, &ctx, frame.modal_open);
        self.finish_layer_drag(&ctx, &input_frame);
        self.show_layer_drag_preview(ui, &input_frame);
        self.handle_pointer_releases(&ctx);
        if self.ensure_single_layout_matches_active() {
            ctx.request_repaint();
        }
    }

    fn visible_panes(&self, layout: EffectiveLayout) -> Vec<VisiblePane> {
        let pane_rects = match layout {
            EffectiveLayout::Single { pane, rect, .. } => vec![PaneRect { pane, rect }],
            EffectiveLayout::SideBySide { left, right, .. } => vec![left, right],
        };
        pane_rects
            .into_iter()
            .filter_map(|pane_rect| {
                let scene = self
                    .workspace
                    .scenes
                    .iter()
                    .find(|scene| scene.pane == pane_rect.pane)?;
                let header = pane_header_rect(pane_rect.rect);
                Some(VisiblePane {
                    key: scene.key,
                    pane: scene.pane,
                    name: scene.name.clone(),
                    frame: pane_rect.rect,
                    canvas: Rect::from_min_max(
                        pos2(pane_rect.rect.left(), header.bottom()),
                        pane_rect.rect.max,
                    ),
                })
            })
            .collect()
    }

    pub(super) fn ensure_single_layout_matches_active(&mut self) -> bool {
        let active_pane = self.workspace.input.active().pane;
        if !self
            .workspace
            .scenes
            .iter()
            .any(|scene| scene.pane == active_pane)
        {
            return false;
        }
        self.workspace.layout.retarget_single_pane(active_pane)
    }
}
