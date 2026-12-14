//! Pointer focus and gesture ownership for scene panes.

use super::id::{PaneId, SceneKey};
use occluview_core::SceneMeshId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PaneTarget {
    pub(crate) scene: SceneKey,
    pub(crate) pane: PaneId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GestureKind {
    Click,
    CameraOrbit,
    CameraPan,
    SculptStroke,
    Lasso,
    Ruler,
    AlignDrag,
    UiControl,
    WorkspaceControl,
    DividerResize,
    LayerDrag,
}

impl GestureKind {
    #[must_use]
    pub(crate) const fn allows_viewport_input(self) -> bool {
        matches!(
            self,
            Self::Click
                | Self::CameraOrbit
                | Self::CameraPan
                | Self::SculptStroke
                | Self::Lasso
                | Self::Ruler
                | Self::AlignDrag
        )
    }
}

/// Gesture owner from press until release or cancellation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GestureOwner {
    pub(crate) target: PaneTarget,
    pub(crate) kind: GestureKind,
    pub(crate) layer: Option<SceneMeshId>,
    start: GestureStart,
}

impl GestureOwner {
    #[must_use]
    pub(crate) fn divider_initial_ratio(self) -> Option<f32> {
        match self.start {
            GestureStart::DividerResize { initial_ratio_bits } => {
                Some(f32::from_bits(initial_ratio_bits))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GestureStart {
    PrimaryPress,
    /// Divider drag start; the ratio is stored as bits so `GestureOwner` keeps `Eq`.
    DividerResize { initial_ratio_bits: u32 },
    SafeGesture,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PointerButtons {
    pub(crate) primary: bool,
    pub(crate) secondary: bool,
    pub(crate) middle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActivationResult {
    Unchanged,
    Activated,
    DeferredUntilInputIdle,
    IgnoredWhileInputFenced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PressResult {
    Begin(GestureOwner),
    ActivateOnly(PaneTarget),
    RouteToCapture(GestureOwner),
    Suppressed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PointerRoute {
    Target(PaneTarget),
    Captured(GestureOwner),
    Suppressed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReleaseResult {
    Finished(GestureOwner),
    Suppressed,
    Unclaimed,
}

/// Active pane plus pointer-input fences across pane transitions.
#[derive(Clone, Debug)]
// One release fence per button; focus is tracked separately.
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct InputArbiter {
    active: PaneTarget,
    capture: Option<GestureOwner>,
    suppress_primary_until_release: bool,
    suppress_secondary_until_release: bool,
    suppress_middle_until_release: bool,
    pending_activation: Option<PaneTarget>,
    focused: bool,
}

impl InputArbiter {
    #[must_use]
    pub(crate) const fn new(active: PaneTarget) -> Self {
        Self {
            active,
            capture: None,
            suppress_primary_until_release: false,
            suppress_secondary_until_release: false,
            suppress_middle_until_release: false,
            pending_activation: None,
            focused: true,
        }
    }

    #[must_use]
    pub(crate) const fn active(&self) -> PaneTarget {
        self.active
    }

    #[must_use]
    pub(crate) const fn capture(&self) -> Option<GestureOwner> {
        self.capture
    }

    #[must_use]
    #[cfg(test)]
    pub(crate) const fn suppresses_primary(&self) -> bool {
        self.suppress_primary_until_release
    }

    /// Deferred while a gesture or fence owns input, so a stroke is never retargeted.
    pub(crate) fn request_activation(&mut self, target: PaneTarget) -> ActivationResult {
        if self.capture.is_some() || self.pointer_is_suppressed() {
            self.pending_activation = Some(target);
            return ActivationResult::DeferredUntilInputIdle;
        }
        if self.active == target {
            ActivationResult::Unchanged
        } else {
            self.active = target;
            ActivationResult::Activated
        }
    }

    /// A press on an inactive pane activates it and consumes the whole press/release.
    pub(crate) fn primary_pressed(
        &mut self,
        target: PaneTarget,
        kind: GestureKind,
        layer: Option<SceneMeshId>,
    ) -> PressResult {
        if !self.focused || self.pointer_is_suppressed() {
            return PressResult::Suppressed;
        }
        if let Some(owner) = self.capture {
            return PressResult::RouteToCapture(owner);
        }
        if self.active != target {
            self.active = target;
            self.suppress_primary_until_release = true;
            return PressResult::ActivateOnly(target);
        }
        let owner = GestureOwner {
            target,
            kind,
            layer,
            start: GestureStart::PrimaryPress,
        };
        self.capture = Some(owner);
        PressResult::Begin(owner)
    }

    /// Begin a divider drag, remembering the split to restore on cancel.
    pub(crate) fn begin_divider_resize(
        &mut self,
        target: PaneTarget,
        initial_ratio: f32,
    ) -> PressResult {
        match self.primary_pressed(target, GestureKind::DividerResize, None) {
            PressResult::Begin(mut owner) => {
                owner.start = GestureStart::DividerResize {
                    initial_ratio_bits: initial_ratio.to_bits(),
                };
                self.capture = Some(owner);
                PressResult::Begin(owner)
            }
            other => other,
        }
    }

    /// Camera gestures activate the hovered pane and capture in one step.
    pub(crate) fn begin_safe_gesture(
        &mut self,
        target: PaneTarget,
        kind: GestureKind,
    ) -> PressResult {
        if !self.focused || self.pointer_is_suppressed() {
            return PressResult::Suppressed;
        }
        if let Some(owner) = self.capture {
            return PressResult::RouteToCapture(owner);
        }
        self.active = target;
        let owner = GestureOwner {
            target,
            kind,
            layer: None,
            start: GestureStart::SafeGesture,
        };
        self.capture = Some(owner);
        PressResult::Begin(owner)
    }

    pub(crate) fn activate_under_pointer(&mut self, target: PaneTarget) -> ActivationResult {
        if self.capture.is_some() || self.pointer_is_suppressed() {
            return ActivationResult::IgnoredWhileInputFenced;
        }
        self.request_activation(target)
    }

    /// Route to the capture, else the hovered pane, else the active pane.
    /// Suppressed while the window is unfocused or a button fence is held.
    #[must_use]
    pub(crate) fn route_pointer(&self, hovered: Option<PaneTarget>) -> PointerRoute {
        if !self.focused || self.pointer_is_suppressed() {
            PointerRoute::Suppressed
        } else if let Some(owner) = self.capture {
            PointerRoute::Captured(owner)
        } else if let Some(target) = hovered {
            PointerRoute::Target(target)
        } else {
            PointerRoute::Target(self.active)
        }
    }

    /// End capture; applies any deferred scene switch.
    pub(crate) fn gesture_finished(&mut self) -> Option<GestureOwner> {
        let owner = self.capture.take()?;
        self.apply_pending_activation_if_idle();
        Some(owner)
    }

    /// Escape cancels the owner and consumes its eventual mouse release.
    pub(crate) fn escape(&mut self, buttons: PointerButtons) -> Option<GestureOwner> {
        let owner = self.capture.take();
        self.suppress_down_buttons(buttons);
        if let Some(owner) = owner {
            match owner.start {
                GestureStart::PrimaryPress | GestureStart::DividerResize { .. } => {
                    self.suppress_primary_until_release = true;
                }
                GestureStart::SafeGesture => match owner.kind {
                    GestureKind::CameraOrbit => self.suppress_secondary_until_release = true,
                    GestureKind::CameraPan => self.suppress_middle_until_release = true,
                    _ => {}
                },
            }
        }
        self.apply_pending_activation_if_idle();
        owner
    }

    /// Focus loss cancels ownership; `buttons` fences presses still held.
    pub(crate) fn focus_lost(&mut self, buttons: PointerButtons) -> Option<GestureOwner> {
        self.focused = false;
        let owner = self.capture.take();
        self.suppress_down_buttons(buttons);
        self.apply_pending_activation_if_idle();
        owner
    }

    /// Fence held buttons when focus returns, so a press from before the loss starts nothing.
    pub(crate) fn focus_gained(&mut self, buttons: PointerButtons) {
        let regained_focus = !self.focused;
        self.focused = true;
        if regained_focus && self.capture.is_none() {
            self.suppress_down_buttons(buttons);
        }
    }

    pub(crate) fn primary_released(&mut self) -> ReleaseResult {
        if self.suppress_primary_until_release {
            self.suppress_primary_until_release = false;
            self.apply_pending_activation_if_idle();
            return ReleaseResult::Suppressed;
        }
        match self.capture {
            Some(owner)
                if matches!(
                    owner.start,
                    GestureStart::PrimaryPress | GestureStart::DividerResize { .. }
                ) =>
            {
                self.gesture_finished()
                    .map_or(ReleaseResult::Unclaimed, ReleaseResult::Finished)
            }
            _ => ReleaseResult::Unclaimed,
        }
    }

    /// Finish a camera gesture only on its own button; chords must not transfer it.
    pub(crate) fn safe_gesture_released(&mut self, kind: GestureKind) -> ReleaseResult {
        if !matches!(kind, GestureKind::CameraOrbit | GestureKind::CameraPan) {
            return ReleaseResult::Unclaimed;
        }
        match self.capture {
            Some(owner) if owner.kind == kind && owner.start == GestureStart::SafeGesture => self
                .gesture_finished()
                .map_or(ReleaseResult::Unclaimed, ReleaseResult::Finished),
            _ => ReleaseResult::Unclaimed,
        }
    }

    /// Clear fences for buttons egui reports as released.
    pub(crate) fn synchronize_pointer_state(&mut self, buttons: PointerButtons) {
        if !buttons.primary {
            self.suppress_primary_until_release = false;
        }
        if !buttons.secondary {
            self.suppress_secondary_until_release = false;
        }
        if !buttons.middle {
            self.suppress_middle_until_release = false;
        }
        self.apply_pending_activation_if_idle();
    }

    fn suppress_down_buttons(&mut self, buttons: PointerButtons) {
        self.suppress_primary_until_release |= buttons.primary;
        self.suppress_secondary_until_release |= buttons.secondary;
        self.suppress_middle_until_release |= buttons.middle;
    }

    /// Stop a press that began on chrome from becoming an orbit or pan in a viewport.
    pub(crate) fn suppress_non_primary_buttons_until_release(&mut self, buttons: PointerButtons) {
        self.suppress_secondary_until_release |= buttons.secondary;
        self.suppress_middle_until_release |= buttons.middle;
    }

    fn pointer_is_suppressed(&self) -> bool {
        self.suppress_primary_until_release
            || self.suppress_secondary_until_release
            || self.suppress_middle_until_release
    }

    fn apply_pending_activation_if_idle(&mut self) {
        if self.capture.is_none() && !self.pointer_is_suppressed() {
            self.apply_pending_activation();
        }
    }

    fn apply_pending_activation(&mut self) {
        if let Some(target) = self.pending_activation.take() {
            self.active = target;
        }
    }
}

#[cfg(test)]
mod tests;
