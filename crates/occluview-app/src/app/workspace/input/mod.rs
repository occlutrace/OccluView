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
    pub(super) fn divider_initial_ratio(self) -> Option<f32> {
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
    DividerResize {
        initial_ratio_bits: u32,
    },
    /// Camera orbit or pan begun on the hovered pane, which activates that pane.
    CameraGesture,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PointerButtons {
    pub(super) primary: bool,
    pub(super) secondary: bool,
    pub(super) middle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum ActivationResult {
    Unchanged,
    Activated,
    DeferredUntilInputIdle,
    IgnoredWhileInputFenced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PressResult {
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
pub(super) enum ReleaseResult {
    Finished(GestureOwner),
    Suppressed,
    Unclaimed,
}

/// Release fences for primary, secondary, and middle pointer buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ButtonFences(u8);

impl ButtonFences {
    const PRIMARY: Self = Self(1 << 0);
    const SECONDARY: Self = Self(1 << 1);
    const MIDDLE: Self = Self(1 << 2);

    const fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }

    fn insert(&mut self, flag: Self) {
        self.0 |= flag.0;
    }

    fn remove(&mut self, flag: Self) {
        self.0 &= !flag.0;
    }

    const fn any(self) -> bool {
        self.0 != 0
    }
}

/// Active pane plus pointer-input fences across pane transitions.
#[derive(Clone, Debug)]
pub(in crate::app) struct InputArbiter {
    active: PaneTarget,
    capture: Option<GestureOwner>,
    fences: ButtonFences,
    pending_activation: Option<PaneTarget>,
    focused: bool,
}

impl InputArbiter {
    #[must_use]
    pub(in crate::app) const fn new(active: PaneTarget) -> Self {
        Self {
            active,
            capture: None,
            fences: ButtonFences(0),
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
    const fn suppresses_primary(&self) -> bool {
        self.fences.contains(ButtonFences::PRIMARY)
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
    pub(super) fn primary_pressed(&mut self, target: PaneTarget, kind: GestureKind) -> PressResult {
        if let Err(result) = self.press_gate() {
            return result;
        }
        if self.active != target {
            self.active = target;
            self.fences.insert(ButtonFences::PRIMARY);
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

    pub(super) fn begin_divider_resize(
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

    pub(super) fn begin_camera_gesture(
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
            start: GestureStart::CameraGesture,
        };
        self.capture = Some(owner);
        PressResult::Begin(owner)
    }

    pub(super) fn activate_under_pointer(&mut self, target: PaneTarget) -> ActivationResult {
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

    pub(super) fn gesture_finished(&mut self) -> Option<GestureOwner> {
        let owner = self.capture.take()?;
        self.apply_pending_activation_if_idle();
        Some(owner)
    }

    /// Cancel the owner and fence held buttons so their releases are consumed.
    pub(super) fn escape(&mut self, buttons: PointerButtons) -> Option<GestureOwner> {
        let owner = self.capture.take();
        self.suppress_down_buttons(buttons);
        if let Some(owner) = owner {
            match owner.start {
                GestureStart::PrimaryPress | GestureStart::DividerResize { .. } => {
                    self.fences.insert(ButtonFences::PRIMARY);
                }
                GestureStart::CameraGesture => match owner.kind {
                    GestureKind::CameraOrbit => self.fences.insert(ButtonFences::SECONDARY),
                    GestureKind::CameraPan => self.fences.insert(ButtonFences::MIDDLE),
                    _ => {}
                },
            }
        }
        self.apply_pending_activation_if_idle();
        owner
    }

    pub(super) fn focus_lost(&mut self, buttons: PointerButtons) -> Option<GestureOwner> {
        self.focused = false;
        let owner = self.capture.take();
        self.suppress_down_buttons(buttons);
        self.apply_pending_activation_if_idle();
        owner
    }

    pub(super) fn focus_gained(&mut self, buttons: PointerButtons) {
        let regained_focus = !self.focused;
        self.focused = true;
        if regained_focus && self.capture.is_none() {
            self.suppress_down_buttons(buttons);
        }
    }

    pub(super) fn primary_released(&mut self) -> ReleaseResult {
        if self.fences.contains(ButtonFences::PRIMARY) {
            self.fences.remove(ButtonFences::PRIMARY);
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
    pub(super) fn camera_gesture_released(&mut self, kind: GestureKind) -> ReleaseResult {
        if !matches!(kind, GestureKind::CameraOrbit | GestureKind::CameraPan) {
            return ReleaseResult::Unclaimed;
        }
        match self.capture {
            Some(owner) if owner.kind == kind && owner.start == GestureStart::CameraGesture => self
                .gesture_finished()
                .map_or(ReleaseResult::Unclaimed, ReleaseResult::Finished),
            _ => ReleaseResult::Unclaimed,
        }
    }

    pub(super) fn synchronize_pointer_state(&mut self, buttons: PointerButtons) {
        if !buttons.primary {
            self.fences.remove(ButtonFences::PRIMARY);
        }
        if !buttons.secondary {
            self.fences.remove(ButtonFences::SECONDARY);
        }
        if !buttons.middle {
            self.fences.remove(ButtonFences::MIDDLE);
        }
        self.apply_pending_activation_if_idle();
    }

    fn suppress_down_buttons(&mut self, buttons: PointerButtons) {
        if buttons.primary {
            self.fences.insert(ButtonFences::PRIMARY);
        }
        if buttons.secondary {
            self.fences.insert(ButtonFences::SECONDARY);
        }
        if buttons.middle {
            self.fences.insert(ButtonFences::MIDDLE);
        }
    }

    pub(super) fn suppress_non_primary_buttons_until_release(&mut self, buttons: PointerButtons) {
        if buttons.secondary {
            self.fences.insert(ButtonFences::SECONDARY);
        }
        if buttons.middle {
            self.fences.insert(ButtonFences::MIDDLE);
        }
    }

    fn pointer_is_suppressed(&self) -> bool {
        self.fences.any()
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
