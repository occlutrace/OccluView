//! Pointer arbitration: which pane a gesture targets and how captures end.

use eframe::egui::{self, Rect};

use super::id::{PaneId, SceneKey};
use super::input::{GestureKind, GestureOwner, PaneTarget, PointerButtons, PressResult};
use super::layout::WorkspaceLayout;
use super::pane_geometry::pane_header_rect;
use crate::app::OccluViewApp;
use crate::app::overlay::EditorTab;
use crate::layers_overlay::current_panel_rect;

/// One visible pane: its scene key, pane id, title, and frame and canvas rectangles.
#[derive(Clone)]
pub(super) struct VisiblePane {
    pub(super) key: SceneKey,
    pub(super) pane: PaneId,
    pub(super) name: String,
    pub(super) frame: Rect,
    pub(super) canvas: Rect,
}

/// Per-frame visible panes, workspace rectangles, and modal state for pointer routing.
pub(super) struct WorkspaceInputFrame<'a> {
    pub(super) central_layer: egui::LayerId,
    pub(super) panes: &'a [VisiblePane],
    pub(super) workspace_rect: Rect,
    pub(super) divider_rect: Option<Rect>,
    pub(super) modal_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GestureCancelReason {
    Escape,
    FocusLost,
}

struct PointerPresses {
    primary: bool,
    secondary: bool,
    middle: bool,
}

struct PointerFrameInput {
    focused: bool,
    buttons: PointerButtons,
    presses: PointerPresses,
    wheel: bool,
}

enum PointerZone {
    Divider,
    LayersPanel,
    WorkspaceChrome,
    NonCentralUi,
    Viewport,
}

struct PointerHit {
    pointer: egui::Pos2,
    zone: PointerZone,
    target: Option<PaneTarget>,
}

impl OccluViewApp {
    /// Route this frame's presses, wheel, F6, and focus changes to panes and gestures.
    pub(super) fn route_pointer_input(
        &mut self,
        ctx: &egui::Context,
        frame: &WorkspaceInputFrame<'_>,
    ) {
        let input = pointer_frame_input(ctx);
        if !input.focused {
            if let Some(owner) = self.workspace.input.focus_lost(input.buttons) {
                self.cancel_captured_gesture(owner, ctx, GestureCancelReason::FocusLost);
            }
            self.workspace.layer_drag = None;
            return;
        }
        self.workspace.input.focus_gained(input.buttons);
        if frame.modal_open || self.ui.modal_dialog_open() {
            if let Some(owner) = self.workspace.input.escape(input.buttons) {
                self.cancel_captured_gesture(owner, ctx, GestureCancelReason::Escape);
            }
            self.workspace.layer_drag = None;
            return;
        }

        if let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) {
            let hit = self.pointer_hit(ctx, frame, pointer);
            if input.presses.primary {
                self.route_primary_press(&hit, frame.workspace_rect, input.buttons);
            } else if input.presses.secondary || input.presses.middle {
                self.route_non_primary_press(&hit, input.buttons, &input.presses);
            } else if input.wheel
                && matches!(hit.zone, PointerZone::Viewport)
                && let Some(target) = hit.target
            {
                // A gesture or fence owns input; the wheel must not queue a later switch.
                let _ = self.workspace.input.activate_under_pointer(target);
            }
        }

        // Establish pointer ownership before F6 so a held gesture is not retargeted.
        if !ctx.text_edit_focused() {
            let backward =
                ctx.input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::F6));
            let forward = !backward
                && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F6));
            if forward || backward {
                self.queue_focus_cycle(backward);
            }
        }
    }

    fn pointer_hit(
        &self,
        ctx: &egui::Context,
        frame: &WorkspaceInputFrame<'_>,
        pointer: egui::Pos2,
    ) -> PointerHit {
        let in_divider = frame
            .divider_rect
            .is_some_and(|divider| divider.expand(0.5).contains(pointer));
        let in_layers_panel = self.is_pointer_over_layers_panel(ctx, pointer, frame.workspace_rect);
        let in_workspace_chrome = self.is_pointer_over_workspace_chrome(pointer, frame.panes);
        let over_noncentral_ui = ctx
            .layer_id_at(pointer)
            .is_some_and(|layer| layer != frame.central_layer);
        let target = (!in_divider && !in_layers_panel && !in_workspace_chrome)
            .then(|| {
                frame
                    .panes
                    .iter()
                    .find(|pane| pane.canvas.contains(pointer))
                    .map(|pane| PaneTarget {
                        scene: pane.key,
                        pane: pane.pane,
                    })
            })
            .flatten();
        let zone = if in_divider {
            PointerZone::Divider
        } else if in_layers_panel {
            PointerZone::LayersPanel
        } else if in_workspace_chrome {
            PointerZone::WorkspaceChrome
        } else if over_noncentral_ui {
            PointerZone::NonCentralUi
        } else {
            PointerZone::Viewport
        };
        PointerHit {
            pointer,
            zone,
            target,
        }
    }

    fn route_primary_press(
        &mut self,
        hit: &PointerHit,
        workspace_rect: Rect,
        buttons: PointerButtons,
    ) {
        let active = self.workspace.input.active();
        match hit.zone {
            PointerZone::Divider => {
                if let WorkspaceLayout::SideBySide { ratio, .. } = self.workspace.layout {
                    // Only the capture and fence side effects matter here.
                    let _ = self.workspace.input.begin_divider_resize(active, ratio);
                }
                self.workspace
                    .input
                    .suppress_non_primary_buttons_until_release(buttons);
            }
            PointerZone::LayersPanel => {
                // Only the capture and fence side effects matter here.
                let _ = self
                    .workspace
                    .input
                    .primary_pressed(active, GestureKind::LayerDrag);
                self.workspace
                    .input
                    .suppress_non_primary_buttons_until_release(buttons);
            }
            PointerZone::WorkspaceChrome => {
                // Only the capture and fence side effects matter here.
                let _ = self
                    .workspace
                    .input
                    .primary_pressed(active, GestureKind::WorkspaceControl);
                self.workspace
                    .input
                    .suppress_non_primary_buttons_until_release(buttons);
            }
            PointerZone::NonCentralUi => {
                // Only the capture and fence side effects matter here.
                let _ = self
                    .workspace
                    .input
                    .primary_pressed(active, GestureKind::UiControl);
                self.workspace
                    .input
                    .suppress_non_primary_buttons_until_release(buttons);
            }
            PointerZone::Viewport => {
                if hit.target.is_none() && workspace_rect.contains(hit.pointer) {
                    // Only the capture and fence side effects matter here.
                    let _ = self
                        .workspace
                        .input
                        .primary_pressed(active, GestureKind::UiControl);
                    self.workspace
                        .input
                        .suppress_non_primary_buttons_until_release(buttons);
                } else if let Some(target) = hit.target {
                    let kind = self.primary_gesture_kind(target.scene);
                    if matches!(
                        self.workspace.input.primary_pressed(target, kind),
                        PressResult::ActivateOnly(_)
                    ) {
                        self.workspace
                            .input
                            .suppress_non_primary_buttons_until_release(buttons);
                    }
                }
            }
        }
    }

    fn route_non_primary_press(
        &mut self,
        hit: &PointerHit,
        buttons: PointerButtons,
        presses: &PointerPresses,
    ) {
        match hit.zone {
            PointerZone::Divider
            | PointerZone::LayersPanel
            | PointerZone::WorkspaceChrome
            | PointerZone::NonCentralUi => {
                self.workspace
                    .input
                    .suppress_non_primary_buttons_until_release(buttons);
            }
            PointerZone::Viewport => {
                let Some(target) = hit.target else {
                    return;
                };
                if presses.secondary {
                    // Camera capture result is not consumed by routing.
                    let _ = self
                        .workspace
                        .input
                        .begin_camera_gesture(target, GestureKind::CameraOrbit);
                } else if presses.middle {
                    // Camera capture result is not consumed by routing.
                    let _ = self
                        .workspace
                        .input
                        .begin_camera_gesture(target, GestureKind::CameraPan);
                }
            }
        }
    }

    /// Whether `pointer` lies over a pane header, scene tab, or scene-create control.
    pub(super) fn is_pointer_over_workspace_chrome(
        &self,
        pointer: egui::Pos2,
        panes: &[VisiblePane],
    ) -> bool {
        panes
            .iter()
            .any(|pane| pane_header_rect(pane.frame).contains(pointer))
            || self
                .workspace
                .scene_tab_rects
                .iter()
                .any(|(_, rect)| rect.contains(pointer))
            || self
                .workspace
                .scene_create_rect
                .is_some_and(|rect| rect.contains(pointer))
    }

    /// Whether `pointer` lies over the Layers panel of the active scene.
    pub(super) fn is_pointer_over_layers_panel(
        &self,
        ctx: &egui::Context,
        pointer: egui::Pos2,
        workspace_rect: Rect,
    ) -> bool {
        let Some(active) = self.workspace.scene(self.workspace.active_id()) else {
            return false;
        };
        let scene_count = active
            .document
            .scene
            .as_deref()
            .map_or(0, |scene| scene.meshes().len());
        current_panel_rect(ctx, workspace_rect, scene_count).contains(pointer)
    }

    fn primary_gesture_kind(&mut self, key: SceneKey) -> GestureKind {
        let Some(scene) = self.scene_context(key) else {
            return GestureKind::Click;
        };
        if scene.tools.bridge_split_active() {
            return GestureKind::Click;
        }
        if scene.tools.sculpt.armed.is_some() {
            GestureKind::SculptStroke
        } else if scene.tools.align.tool.is_armed() {
            GestureKind::AlignDrag
        } else if scene.tools.measure.mode().is_some() {
            GestureKind::Ruler
        } else if scene.document.edit_mode.has_active_session()
            && scene.tools.editor_tab == EditorTab::EditMesh
        {
            GestureKind::Lasso
        } else {
            GestureKind::Click
        }
    }

    fn cancel_captured_gesture(
        &mut self,
        owner: GestureOwner,
        ctx: &egui::Context,
        reason: GestureCancelReason,
    ) {
        match owner.kind {
            GestureKind::DividerResize => {
                if restore_divider_ratio(&mut self.workspace.layout, owner)
                    && matches!(self.workspace.layout, WorkspaceLayout::SideBySide { .. })
                {
                    self.workspace.saved_split = Some(self.workspace.layout);
                }
                return;
            }
            GestureKind::LayerDrag => {
                self.workspace.layer_drag = None;
                return;
            }
            GestureKind::UiControl | GestureKind::WorkspaceControl => return,
            GestureKind::Click
            | GestureKind::CameraOrbit
            | GestureKind::CameraPan
            | GestureKind::SculptStroke
            | GestureKind::Lasso
            | GestureKind::Ruler
            | GestureKind::AlignDrag => {}
        }
        let Some(mut scene) = self.scene_context(owner.target.scene) else {
            return;
        };
        match owner.kind {
            GestureKind::CameraOrbit => {
                scene.release_viewport_orbit_cursor(ctx);
                scene.scene_ui.viewport_secondary_gesture_moved_since_press = false;
            }
            GestureKind::Click if reason == GestureCancelReason::FocusLost => {
                if scene.tools.bridge_split_active() {
                    scene.teardown_bridge_split();
                    scene.document.mesh_selection_drag = None;
                    scene.render.invalidation.overlay_tools_changed();
                } else if scene.tools.cut_view.cancel_pointer_gesture() {
                    scene.render.invalidation.overlay_tools_changed();
                    ctx.request_repaint();
                }
            }
            GestureKind::SculptStroke => scene.abort_sculpt_stroke(),
            GestureKind::Lasso => {
                scene.document.mesh_selection_drag = None;
                ctx.request_repaint();
            }
            GestureKind::Ruler => match reason {
                GestureCancelReason::Escape => scene.disarm_measure_and_probe_cut(),
                GestureCancelReason::FocusLost => {
                    scene.tools.measure.cancel_ruler_drag();
                    ctx.request_repaint();
                }
            },
            GestureKind::AlignDrag => match reason {
                GestureCancelReason::Escape => scene.cancel_align_session(ctx),
                GestureCancelReason::FocusLost => scene.rollback_align_drag(),
            },
            GestureKind::CameraPan
            | GestureKind::Click
            | GestureKind::UiControl
            | GestureKind::WorkspaceControl
            | GestureKind::DividerResize
            | GestureKind::LayerDrag => {}
        }
    }

    fn queue_focus_cycle(&mut self, backwards: bool) {
        if self.workspace.scenes.len() < 2 {
            return;
        }
        let active = self.workspace.input.active();
        let current = self
            .workspace
            .scenes
            .iter()
            .position(|scene| scene.key == active.scene)
            .unwrap_or(0);
        let next = if backwards {
            (current + self.workspace.scenes.len() - 1) % self.workspace.scenes.len()
        } else {
            (current + 1) % self.workspace.scenes.len()
        };
        let scene = &self.workspace.scenes[next];
        // Activation may defer until input is idle; F6 cycles on the next focus.
        let _ = self.workspace.input.request_activation(PaneTarget {
            scene: scene.key,
            pane: scene.pane,
        });
    }

    /// Finish primary, orbit, and pan gestures on release and clear released fences.
    pub(super) fn handle_pointer_releases(&mut self, ctx: &egui::Context) {
        let (buttons, primary_released, secondary_released, middle_released) = ctx.input(|input| {
            (
                pointer_buttons(input),
                input.pointer.button_released(egui::PointerButton::Primary),
                input
                    .pointer
                    .button_released(egui::PointerButton::Secondary),
                input.pointer.button_released(egui::PointerButton::Middle),
            )
        });
        if primary_released {
            // Release results are reflected by the synchronized pointer state below.
            let _ = self.workspace.input.primary_released();
        }
        if secondary_released {
            // Release results are reflected by the synchronized pointer state below.
            let _ = self
                .workspace
                .input
                .camera_gesture_released(GestureKind::CameraOrbit);
        }
        if middle_released {
            // Release results are reflected by the synchronized pointer state below.
            let _ = self
                .workspace
                .input
                .camera_gesture_released(GestureKind::CameraPan);
        }
        self.workspace.input.synchronize_pointer_state(buttons);
    }

    /// Cancel the workspace-owned gesture when Escape is pressed outside text entry and modals.
    pub(super) fn handle_workspace_escape(&mut self, ctx: &egui::Context, modal_open: bool) {
        if modal_open || ctx.text_edit_focused() {
            return;
        }

        let owner = self.workspace.input.capture();
        if !workspace_owns_escape(self.workspace.layer_drag.is_some(), owner) {
            return;
        }
        if !ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            return;
        }

        self.workspace.layer_drag = None;
        let buttons = ctx.input(pointer_buttons);
        if let Some(owner) = self.workspace.input.escape(buttons) {
            self.cancel_captured_gesture(owner, ctx, GestureCancelReason::Escape);
        }
    }
}

fn pointer_buttons(input: &egui::InputState) -> PointerButtons {
    PointerButtons {
        primary: input.pointer.button_down(egui::PointerButton::Primary),
        secondary: input.pointer.button_down(egui::PointerButton::Secondary),
        middle: input.pointer.button_down(egui::PointerButton::Middle),
    }
}

fn pointer_frame_input(ctx: &egui::Context) -> PointerFrameInput {
    let (focused, buttons, primary, secondary, middle, wheel) = ctx.input(|input| {
        (
            input.focused,
            pointer_buttons(input),
            input.pointer.button_pressed(egui::PointerButton::Primary),
            input.pointer.button_pressed(egui::PointerButton::Secondary),
            input.pointer.button_pressed(egui::PointerButton::Middle),
            input.raw.events.iter().any(|event| {
                matches!(event, egui::Event::MouseWheel { .. } | egui::Event::Zoom(_))
            }),
        )
    });
    PointerFrameInput {
        focused,
        buttons,
        presses: PointerPresses {
            primary,
            secondary,
            middle,
        },
        wheel,
    }
}

/// Whether the workspace consumes Escape: any captured gesture other than a plain click,
/// or a layer drag with no captured gesture.
pub(super) fn workspace_owns_escape(layer_drag_active: bool, owner: Option<GestureOwner>) -> bool {
    let owner_needs_cancel = owner.is_some_and(|owner| {
        matches!(
            owner.kind,
            GestureKind::CameraOrbit
                | GestureKind::CameraPan
                | GestureKind::SculptStroke
                | GestureKind::Lasso
                | GestureKind::Ruler
                | GestureKind::AlignDrag
                | GestureKind::UiControl
                | GestureKind::WorkspaceControl
                | GestureKind::DividerResize
                | GestureKind::LayerDrag
        )
    });
    owner_needs_cancel || (layer_drag_active && owner.is_none())
}

/// Restores the ratio captured at divider press.
///
/// Returns false when the owner is not a divider drag or the layout already has that ratio.
pub(super) fn restore_divider_ratio(layout: &mut WorkspaceLayout, owner: GestureOwner) -> bool {
    let Some(ratio) = owner.divider_initial_ratio() else {
        return false;
    };
    let restored = layout.with_ratio(ratio);
    if restored == *layout {
        return false;
    }
    *layout = restored;
    true
}
