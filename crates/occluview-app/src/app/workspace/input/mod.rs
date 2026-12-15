//! Pointer focus and gesture ownership for scene panes.

use super::id::{PaneId, SceneKey};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::app) struct PaneTarget {
    pub(in crate::app) scene: SceneKey,
    pub(in crate::app) pane: PaneId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum GestureKind {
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
    pub(in crate::app) const fn allows_viewport_input(self) -> bool {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct GestureOwner {
    pub(in crate::app) target: PaneTarget,
    pub(in crate::app) kind: GestureKind,
    start: GestureStart,
}

impl GestureOwner {
    #[must_use]
    pub(in crate::app) fn divider_initial_ratio(self) -> Option<f32> {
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
    /// Camera orbit or pan begun on the hovered pane, which activates that pane.
    SafeGesture,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) struct PointerButtons {
    pub(in crate::app) primary: bool,
    pub(in crate::app) secondary: bool,
    pub(in crate::app) middle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum ActivationResult {
    Unchanged,
    Activated,
    DeferredUntilInputIdle,
    IgnoredWhileInputFenced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum PressResult {
    Begin(GestureOwner),
    ActivateOnly(PaneTarget),
    RouteToCapture(GestureOwner),
    Suppressed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum PointerRoute {
    Target(PaneTarget),
    Captured(GestureOwner),
    Suppressed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum ReleaseResult {
    Finished(GestureOwner),
    Suppressed,
    Unclaimed,
}

/// Active pane plus pointer-input fences across pane transitions.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one release fence per button; focus is tracked separately"
)]
pub(in crate::app) struct InputArbiter {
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
    pub(in crate::app) const fn new(active: PaneTarget) -> Self {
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
    pub(in crate::app) const fn active(&self) -> PaneTarget {
        self.active
    }

    #[must_use]
    pub(in crate::app) const fn capture(&self) -> Option<GestureOwner> {
        self.capture
    }

    #[must_use]
    #[cfg(test)]
    pub(in crate::app) const fn suppresses_primary(&self) -> bool {
        self.suppress_primary_until_release
    }

    /// Deferred while a gesture or fence owns input.
    pub(in crate::app) fn request_activation(&mut self, target: PaneTarget) -> ActivationResult {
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

    fn press_gate(&self) -> Result<(), PressResult> {
        if !self.focused || self.pointer_is_suppressed() {
            return Err(PressResult::Suppressed);
        }
        if let Some(owner) = self.capture {
            return Err(PressResult::RouteToCapture(owner));
        }
        Ok(())
    }

    /// A press on an inactive pane activates it and consumes the whole press/release.
    pub(in crate::app) fn primary_pressed(
        &mut self,
        target: PaneTarget,
        kind: GestureKind,
    ) -> PressResult {
        if let Err(result) = self.press_gate() {
            return result;
        }
        if self.active != target {
            self.active = target;
            self.suppress_primary_until_release = true;
            return PressResult::ActivateOnly(target);
        }
        let owner = GestureOwner {
            target,
            kind,
            start: GestureStart::PrimaryPress,
        };
        self.capture = Some(owner);
        PressResult::Begin(owner)
    }

    pub(in crate::app) fn begin_divider_resize(
        &mut self,
        target: PaneTarget,
        initial_ratio: f32,
    ) -> PressResult {
        match self.primary_pressed(target, GestureKind::DividerResize) {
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

    pub(in crate::app) fn begin_safe_gesture(
        &mut self,
        target: PaneTarget,
        kind: GestureKind,
    ) -> PressResult {
        if let Err(result) = self.press_gate() {
            return result;
        }
        self.active = target;
        let owner = GestureOwner {
            target,
            kind,
            start: GestureStart::SafeGesture,
        };
        self.capture = Some(owner);
        PressResult::Begin(owner)
    }

    pub(in crate::app) fn activate_under_pointer(&mut self, target: PaneTarget) -> ActivationResult {
        if self.capture.is_some() || self.pointer_is_suppressed() {
            return ActivationResult::IgnoredWhileInputFenced;
        }
        self.request_activation(target)
    }

    /// Route to the capture, else the hovered pane, else the active pane; suppressed while
    /// unfocused or fenced.
    #[must_use]
    pub(in crate::app) fn route_pointer(&self, hovered: Option<PaneTarget>) -> PointerRoute {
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

    pub(in crate::app) fn gesture_finished(&mut self) -> Option<GestureOwner> {
        let owner = self.capture.take()?;
        self.apply_pending_activation_if_idle();
        Some(owner)
    }

    /// Cancel the owner and fence held buttons so their releases are consumed.
    pub(in crate::app) fn escape(&mut self, buttons: PointerButtons) -> Option<GestureOwner> {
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

    pub(in crate::app) fn focus_lost(&mut self, buttons: PointerButtons) -> Option<GestureOwner> {
        self.focused = false;
        let owner = self.capture.take();
        self.suppress_down_buttons(buttons);
        self.apply_pending_activation_if_idle();
        owner
    }

    pub(in crate::app) fn focus_gained(&mut self, buttons: PointerButtons) {
        let regained_focus = !self.focused;
        self.focused = true;
        if regained_focus && self.capture.is_none() {
            self.suppress_down_buttons(buttons);
        }
    }

    pub(in crate::app) fn primary_released(&mut self) -> ReleaseResult {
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
    pub(in crate::app) fn safe_gesture_released(&mut self, kind: GestureKind) -> ReleaseResult {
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

    pub(in crate::app) fn synchronize_pointer_state(&mut self, buttons: PointerButtons) {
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

    pub(in crate::app) fn suppress_non_primary_buttons_until_release(&mut self, buttons: PointerButtons) {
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
