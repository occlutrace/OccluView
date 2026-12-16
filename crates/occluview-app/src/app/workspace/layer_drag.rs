//! Layer drag: resolving the drop target, previewing it, and queueing the transfer.

use eframe::egui::{self, Rect, pos2, vec2};

use super::commands::{
    LayerDragPayload, LayerDropTarget, LayerIds, SplitSide, TransferDestination, WorkspaceCommand,
};
use super::layout::edge_drop_band;
use super::pointer::WorkspaceInputFrame;
use crate::app::OccluViewApp;
use crate::i18n::message_id;
use crate::layers_overlay::color32_from_tint;
use crate::ui::icons::{AppIcon, paint};
use crate::ui::theme::ThemeTokens;

/// Distance outside an edge band that keeps the split-edge target active
/// after the pointer leaves the band.
const EDGE_DROP_ZONE_RELEASE_MARGIN: f32 = 40.0;

const MAX_DRAG_LABEL_CHARS: usize = 64;

/// Fade duration for the layer drop highlight in seconds.
const DROP_HIGHLIGHT_FADE_SEC: f32 = 0.14;
/// Alpha threshold below which the drop highlight is treated as invisible.
const DROP_HIGHLIGHT_ALPHA_EPSILON: f32 = 0.002;
/// Fill opacity share for non-pane layer drop targets.
const DROP_TARGET_FILL_SHARE: f32 = 0.12;
/// Corner radius of the layer drop target highlight in points.
const DROP_TARGET_RADIUS: f32 = 3.0;
/// Font size of the drag ghost label in points.
const DRAG_GHOST_FONT_SIZE: f32 = 13.0;
/// Horizontal offset of the drag ghost from the pointer in points.
const DRAG_GHOST_OFFSET_X: f32 = 16.0;
/// Vertical offset of the drag ghost from the pointer in points.
const DRAG_GHOST_OFFSET_Y: f32 = 18.0;
/// Horizontal gap between the ghost badge and label in points.
const DRAG_GHOST_LABEL_GAP: f32 = 10.0;
/// Corner radius of the drag ghost chip in points.
const DRAG_GHOST_RADIUS: f32 = 8.0;
/// Corner radius of the drag ghost badge in points.
const DRAG_GHOST_BADGE_RADIUS: f32 = 7.0;
/// Inset of the icon inside the drag ghost badge in points.
const DRAG_GHOST_ICON_INSET: f32 = 7.0;
/// Opacity of the drag ghost badge when the drop is accepted.
const DRAG_GHOST_ACCEPTED_OPACITY: f32 = 0.9;
/// Opacity of the drag ghost badge when the drop is refused.
const DRAG_GHOST_REFUSED_OPACITY: f32 = 0.35;
/// Minimum target height that can show the drop label pill in points.
const DROP_LABEL_MIN_TARGET_HEIGHT: f32 = 60.0;
/// Font size of the drop label pill text in points.
const DROP_LABEL_FONT_SIZE: f32 = 14.0;
/// Horizontal padding of the drop label pill in points.
const DROP_LABEL_PADDING_X: f32 = 24.0;
/// Vertical padding of the drop label pill in points.
const DROP_LABEL_PADDING_Y: f32 = 16.0;
/// Corner radius of the drop label pill in points.
const DROP_LABEL_RADIUS: f32 = 6.0;
/// Horizontal offset of drop label text inside the pill in points.
const DROP_LABEL_TEXT_OFFSET_X: f32 = 12.0;
/// Vertical offset of drop label text inside the pill in points.
const DROP_LABEL_TEXT_OFFSET_Y: f32 = 8.0;
/// Red weight in the ghost icon luma calculation.
const GHOST_ICON_LUMA_RED: f32 = 0.299;
/// Green weight in the ghost icon luma calculation.
const GHOST_ICON_LUMA_GREEN: f32 = 0.587;
/// Blue weight in the ghost icon luma calculation.
const GHOST_ICON_LUMA_BLUE: f32 = 0.114;
/// Luma threshold above which the ghost icon uses dark ink.
const GHOST_ICON_LUMA_THRESHOLD: f32 = 140.0;
/// Dark ghost icon ink color.
const DARK_GHOST_ICON_INK: egui::Color32 = egui::Color32::from_rgb(20, 24, 30);

impl OccluViewApp {
    /// Resolve where a live layer drag would land; preview and release share it.
    /// Precedence: another scene's tab, new-scene control, chrome or Layers panel (cancel),
    /// another scene's canvas, then split edge while one scene is open; the source never qualifies.
    fn resolve_layer_drop_target(
        &self,
        ctx: &egui::Context,
        pointer: egui::Pos2,
        frame: &WorkspaceInputFrame<'_>,
        payload: &LayerDragPayload,
    ) -> Option<LayerDropTarget> {
        if let Some((key, rect)) = self
            .workspace
            .scene_tab_rects
            .iter()
            .find(|(key, rect)| *key != payload.source && rect.contains(pointer))
        {
            return Some(LayerDropTarget::SceneTab {
                key: *key,
                rect: *rect,
            });
        }
        if self.workspace.scenes.len() < 2
            && let Some(rect) = self
                .workspace
                .scene_create_rect
                .filter(|rect| rect.contains(pointer))
        {
            return Some(LayerDropTarget::NewScene { rect });
        }
        // Chrome and the Layers panel overlay the canvases; `None` means cancel.
        if self.is_pointer_over_workspace_chrome(pointer, frame.panes)
            || self.is_pointer_over_layers_panel(ctx, pointer, frame.workspace_rect)
        {
            return None;
        }
        if let Some(pane) = frame
            .panes
            .iter()
            .find(|pane| pane.key != payload.source && pane.canvas.contains(pointer))
        {
            return Some(LayerDropTarget::Pane {
                key: pane.key,
                rect: pane.canvas,
            });
        }
        if self.workspace.scenes.len() >= 2 || !frame.workspace_rect.contains(pointer) {
            return None;
        }
        let edge_band = |side: SplitSide| edge_drop_band(frame.workspace_rect, side);
        for side in [SplitSide::Left, SplitSide::Right] {
            let rect = edge_band(side);
            if rect.contains(pointer) {
                return Some(LayerDropTarget::SplitEdge { side, rect });
            }
        }
        match self.workspace.layer_drop_target {
            Some(LayerDropTarget::SplitEdge { side, rect })
                if rect.expand(EDGE_DROP_ZONE_RELEASE_MARGIN).contains(pointer) =>
            {
                Some(LayerDropTarget::SplitEdge { side, rect })
            }
            _ => None,
        }
    }

    pub(super) fn finish_layer_drag(
        &mut self,
        ctx: &egui::Context,
        frame: &WorkspaceInputFrame<'_>,
    ) {
        if self.workspace.layer_drag.is_none() {
            return;
        }
        let (released, held) = ctx.input(|input| {
            (
                input.pointer.button_released(egui::PointerButton::Primary),
                input.pointer.primary_down(),
            )
        });
        if !released {
            // Without a held button the drag cannot complete, for example after focus loss.
            if !held {
                self.workspace.layer_drag = None;
            }
            return;
        }
        if frame.modal_open || self.ui.modal_dialog_open() {
            return;
        }
        let Some(pointer) = ctx.input(|input| {
            input
                .pointer
                .interact_pos()
                .or_else(|| input.pointer.hover_pos())
        }) else {
            // No pointer position on the release frame.
            return;
        };
        let Some(payload) = self.workspace.layer_drag.clone() else {
            return;
        };
        let target = self.resolve_layer_drop_target(ctx, pointer, frame, &payload);
        // The preview fades the last target out, so the highlight does not vanish.
        self.workspace.layer_drag = None;
        match target {
            Some(LayerDropTarget::SceneTab { key, .. } | LayerDropTarget::Pane { key, .. }) => {
                self.queue_layer_transfer(payload, TransferDestination::Existing(key));
            }
            Some(LayerDropTarget::NewScene { .. }) => {
                self.create_scene_for_layer_transfer(payload, SplitSide::Right);
            }
            Some(LayerDropTarget::SplitEdge { side, .. }) => {
                self.create_scene_for_layer_transfer(payload, side);
            }
            None => {}
        }
    }

    fn create_scene_for_layer_transfer(&mut self, payload: LayerDragPayload, side: SplitSide) {
        let Ok(scene) = self.workspace.ids.allocate_scene() else {
            return;
        };
        let Ok(pane) = self.workspace.ids.allocate_pane_id() else {
            return;
        };
        self.queue_layer_transfer(
            payload,
            TransferDestination::CreateBeside { scene, pane, side },
        );
    }

    fn queue_layer_transfer(
        &mut self,
        payload: LayerDragPayload,
        destination: TransferDestination,
    ) {
        self.workspace
            .commands
            .push_back(WorkspaceCommand::Transfer {
                source: payload.source,
                destination,
                layers: LayerIds::one(payload.layer),
            });
    }

    pub(super) fn show_layer_drag_preview(
        &mut self,
        ui: &mut egui::Ui,
        frame: &WorkspaceInputFrame<'_>,
    ) {
        let ctx = ui.ctx().clone();
        let payload = self.workspace.layer_drag.clone();
        let pointer = ctx.input(|input| input.pointer.hover_pos());
        let target = match (&payload, pointer) {
            (Some(payload), Some(pointer)) if !frame.modal_open && !self.ui.modal_dialog_open() => {
                self.resolve_layer_drop_target(&ctx, pointer, frame, payload)
            }
            _ => None,
        };
        // One id drives both fade directions, so appear and clear read as a transition.
        let alpha = ctx.animate_bool_with_time(
            egui::Id::new("layer-drop-highlight"),
            target.is_some(),
            DROP_HIGHLIGHT_FADE_SEC,
        );
        if target.is_some() || alpha > DROP_HIGHLIGHT_ALPHA_EPSILON {
            ctx.request_repaint();
        }
        let painted = target.or(self.workspace.layer_drop_target);
        self.workspace.layer_drop_target =
            if target.is_none() && alpha <= DROP_HIGHLIGHT_ALPHA_EPSILON {
                None
            } else {
                painted
            };
        if let Some(painted) = painted
            && alpha > DROP_HIGHLIGHT_ALPHA_EPSILON
        {
            let accent = ThemeTokens::from_ui(ui).accent();
            // Fill other targets; stroke a whole pane's border only.
            let (fill_share, stroke_width) = match painted {
                LayerDropTarget::Pane { .. } => (0.0, 2.0),
                _ => (DROP_TARGET_FILL_SHARE, 1.0),
            };
            let rect = painted.rect();
            if fill_share > 0.0 {
                ui.painter().rect_filled(
                    rect,
                    DROP_TARGET_RADIUS,
                    accent.gamma_multiply(fill_share * alpha),
                );
            }
            ui.painter().rect_stroke(
                rect,
                DROP_TARGET_RADIUS,
                egui::Stroke::new(stroke_width, accent.gamma_multiply(alpha)),
                egui::StrokeKind::Inside,
            );
        }
        let (Some(payload), Some(pointer)) = (payload, pointer) else {
            return;
        };
        if let Some(target) = target {
            self.paint_layer_drop_label(ui.painter(), target, frame.workspace_rect);
        }
        ctx.set_cursor_icon(if target.is_some() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::NotAllowed
        });
        Self::paint_layer_drag_ghost(ui.painter(), pointer, &payload, target.is_some());
    }

    fn paint_layer_drag_ghost(
        painter: &egui::Painter,
        at: egui::Pos2,
        payload: &LayerDragPayload,
        accepted: bool,
    ) {
        const PAD: f32 = 8.0;

        const BADGE: f32 = 34.0;
        let tokens = ThemeTokens::from_painter(painter);
        let tint = color32_from_tint(payload.tint);
        let galley = painter.layout_no_wrap(
            drag_label_text(&payload.label),
            egui::FontId::proportional(DRAG_GHOST_FONT_SIZE),
            tokens.text(),
        );
        let chip = Rect::from_min_size(
            at + vec2(DRAG_GHOST_OFFSET_X, DRAG_GHOST_OFFSET_Y),
            vec2(
                PAD + BADGE + DRAG_GHOST_LABEL_GAP + galley.size().x + PAD,
                BADGE + PAD * 2.0,
            ),
        );
        let stroke = if accepted {
            tokens.accent()
        } else {
            tokens.hairline()
        };
        painter.rect_filled(chip, DRAG_GHOST_RADIUS, tokens.panel_fill());
        painter.rect_stroke(
            chip,
            DRAG_GHOST_RADIUS,
            egui::Stroke::new(1.0, stroke),
            egui::StrokeKind::Inside,
        );
        let badge = Rect::from_min_size(chip.min + vec2(PAD, PAD), egui::Vec2::splat(BADGE));
        painter.rect_filled(
            badge,
            DRAG_GHOST_BADGE_RADIUS,
            tint.gamma_multiply(if accepted {
                DRAG_GHOST_ACCEPTED_OPACITY
            } else {
                DRAG_GHOST_REFUSED_OPACITY
            }),
        );
        paint(
            painter,
            badge.shrink(DRAG_GHOST_ICON_INSET),
            AppIcon::SurfaceMode,
            ghost_icon_ink(tint),
        );
        painter.galley(
            pos2(
                badge.right() + DRAG_GHOST_LABEL_GAP,
                chip.center().y - galley.size().y * 0.5,
            ),
            galley,
            tokens.text(),
        );
    }

    fn paint_layer_drop_label(
        &self,
        painter: &egui::Painter,
        target: LayerDropTarget,
        workspace_rect: Rect,
    ) {
        let tokens = ThemeTokens::from_painter(painter);
        let rect = target.rect();
        // Short targets (tab or create control) cannot hold the pill.
        if rect.height() <= DROP_LABEL_MIN_TARGET_HEIGHT {
            return;
        }
        let Some(label) = self.layer_drop_label(target) else {
            return;
        };
        let galley = painter.layout_no_wrap(
            drag_label_text(&label),
            egui::FontId::proportional(DROP_LABEL_FONT_SIZE),
            tokens.text(),
        );
        // Shift the pill back inside the workspace so the panel cannot clip it.
        let wanted = Rect::from_center_size(
            rect.center(),
            galley.size() + vec2(DROP_LABEL_PADDING_X, DROP_LABEL_PADDING_Y),
        );
        let shift = vec2(
            (workspace_rect.left() - wanted.left()).max(0.0)
                - (wanted.right() - workspace_rect.right()).max(0.0),
            (workspace_rect.top() - wanted.top()).max(0.0)
                - (wanted.bottom() - workspace_rect.bottom()).max(0.0),
        );
        let label_rect = wanted.translate(shift);
        painter.rect_filled(label_rect, DROP_LABEL_RADIUS, tokens.panel_fill());
        painter.galley(
            label_rect.min + vec2(DROP_LABEL_TEXT_OFFSET_X, DROP_LABEL_TEXT_OFFSET_Y),
            galley,
            tokens.text(),
        );
    }

    /// Name of the scene a drop would land in.
    fn layer_drop_label(&self, target: LayerDropTarget) -> Option<String> {
        match target {
            LayerDropTarget::SceneTab { key, .. } | LayerDropTarget::Pane { key, .. } => self
                .workspace
                .scenes
                .iter()
                .find(|scene| scene.key == key)
                .map(|scene| scene.name.clone()),
            LayerDropTarget::NewScene { .. } | LayerDropTarget::SplitEdge { .. } => {
                let number = self.workspace.ids.peek_scene_id()?.get().to_string();
                Some(
                    self.ui
                        .locale
                        .tr_with(message_id!("workspace-scene-name"), &[("number", &number)]),
                )
            }
        }
    }
}

/// Ink for the badge glyph: near-black on a light tint, white on a dark one.
fn ghost_icon_ink(tint: egui::Color32) -> egui::Color32 {
    let luma = GHOST_ICON_LUMA_RED * f32::from(tint.r())
        + GHOST_ICON_LUMA_GREEN * f32::from(tint.g())
        + GHOST_ICON_LUMA_BLUE * f32::from(tint.b());
    if luma > GHOST_ICON_LUMA_THRESHOLD {
        DARK_GHOST_ICON_INK
    } else {
        egui::Color32::WHITE
    }
}

fn drag_label_text(label: &str) -> String {
    if label.chars().count() <= MAX_DRAG_LABEL_CHARS {
        return label.to_owned();
    }
    let mut text: String = label.chars().take(MAX_DRAG_LABEL_CHARS - 1).collect();
    text.push('…');
    text
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, LayerId, Order, Rect, pos2, vec2};

    use occluview_core::{Mesh, SceneMesh};

    use super::MAX_DRAG_LABEL_CHARS;
    use super::drag_label_text;
    use crate::app::app_test_support::test_app;
    use crate::app::workspace::commands::{LayerDragPayload, LayerDropTarget, SplitSide};
    use crate::app::workspace::id::SceneKey;
    use crate::app::workspace::layout::edge_drop_band;
    use crate::app::workspace::pointer::{VisiblePane, WorkspaceInputFrame};

    fn layer_payload(source: SceneKey) -> LayerDragPayload {
        LayerDragPayload {
            source,
            layer: SceneMesh::new(Mesh::empty()).id(),
            label: "layer".to_owned(),
            tint: [0.0; 4],
        }
    }

    fn input_frame(panes: &[VisiblePane], workspace_rect: Rect) -> WorkspaceInputFrame<'_> {
        WorkspaceInputFrame {
            central_layer: LayerId::new(Order::Background, egui::Id::new("layer-drag-test")),
            panes,
            workspace_rect,
            divider_rect: None,
            modal_open: false,
        }
    }

    #[test]
    fn source_scene_canvas_is_not_a_target_and_middle_cancels() {
        let app = test_app("layer-drag-source");
        let scene = &app.workspace.scenes[0];
        let workspace = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
        let panes = [VisiblePane {
            key: scene.key,
            pane: scene.pane,
            name: scene.name.clone(),
            frame: workspace,
            canvas: workspace,
        }];
        let frame = input_frame(&panes, workspace);
        let ctx = egui::Context::default();
        let payload = layer_payload(scene.key);

        assert_eq!(
            app.resolve_layer_drop_target(&ctx, pos2(550.0, 560.0), &frame, &payload),
            None
        );
        assert_eq!(
            app.resolve_layer_drop_target(&ctx, pos2(100.0, 560.0), &frame, &payload),
            Some(LayerDropTarget::SplitEdge {
                side: SplitSide::Left,
                rect: edge_drop_band(workspace, SplitSide::Left),
            })
        );
    }

    #[test]
    fn split_edge_target_persists_only_inside_the_release_margin() {
        let mut app = test_app("layer-drag-margin");
        let scene_key = app.workspace.scenes[0].key;
        let scene_pane = app.workspace.scenes[0].pane;
        let workspace = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
        let split = LayerDropTarget::SplitEdge {
            side: SplitSide::Left,
            rect: edge_drop_band(workspace, SplitSide::Left),
        };
        app.workspace.layer_drop_target = Some(split);
        let panes = [VisiblePane {
            key: scene_key,
            pane: scene_pane,
            name: String::new(),
            frame: workspace,
            canvas: workspace,
        }];
        let frame = input_frame(&panes, workspace);
        let ctx = egui::Context::default();
        let payload = layer_payload(scene_key);

        assert_eq!(
            app.resolve_layer_drop_target(&ctx, pos2(420.0, 560.0), &frame, &payload),
            Some(split)
        );
        assert_eq!(
            app.resolve_layer_drop_target(&ctx, pos2(460.0, 560.0), &frame, &payload),
            None
        );
    }

    #[test]
    fn scene_create_control_is_a_target_and_source_tab_cancels() {
        let mut app = test_app("layer-drag-create-chrome");
        let scene_key = app.workspace.scenes[0].key;
        let scene_pane = app.workspace.scenes[0].pane;
        let workspace = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
        let panes = [VisiblePane {
            key: scene_key,
            pane: scene_pane,
            name: String::new(),
            frame: workspace,
            canvas: workspace,
        }];
        let frame = input_frame(&panes, workspace);
        let ctx = egui::Context::default();
        let payload = layer_payload(scene_key);
        let create = Rect::from_min_size(pos2(700.0, 560.0), vec2(80.0, 20.0));
        app.workspace.scene_create_rect = Some(create);
        assert_eq!(
            app.resolve_layer_drop_target(&ctx, pos2(720.0, 570.0), &frame, &payload),
            Some(LayerDropTarget::NewScene { rect: create })
        );
        let tab = Rect::from_min_size(pos2(700.0, 400.0), vec2(80.0, 20.0));
        app.workspace.scene_tab_rects = vec![(scene_key, tab)];
        assert_eq!(
            app.resolve_layer_drop_target(&ctx, pos2(720.0, 410.0), &frame, &payload),
            None,
            "chrome cancels the drag even inside the source canvas"
        );
    }

    #[test]
    fn drag_label_text_caps_untrusted_layer_names() {
        let long = "x".repeat(10_000);
        let text = drag_label_text(&long);
        assert_eq!(text.chars().count(), MAX_DRAG_LABEL_CHARS);
        assert!(text.ends_with('…'));
        assert_eq!(drag_label_text("short"), "short");
    }
}
