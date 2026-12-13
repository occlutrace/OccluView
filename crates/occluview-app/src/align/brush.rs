//! Exclusion-brush state: open flag, radius, stroke direction, and target scan.

/// Smallest usable brush, in millimetres. The Brush panel's sliders use it too,
/// so the UI range cannot drift from the clamp.
pub(crate) const MIN_RADIUS_MM: f32 = 0.1;
/// Largest usable brush, in millimetres.
pub(crate) const MAX_RADIUS_MM: f32 = 20.0;
/// Starting brush size in millimetres, about a cusp.
const DEFAULT_RADIUS_MM: f32 = 1.5;
/// Starting radius for automatic marking, in millimetres.
const DEFAULT_AUTO_RADIUS_MM: f32 = 3.0;
/// Millimetres per wheel notch.
const WHEEL_STEP_MM: f32 = 0.25;

use crate::align::align_markings::AlignSide;

/// Which scan(s) the Brush tool acts on.
///
/// `Both` is the default: one stroke paints the surface under the cursor and a whole-mesh command reaches both scans.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BrushTarget {
    /// Every scan of the pair.
    #[default]
    Both,
    /// Only the scan being placed.
    Moving,
    /// Only the scan that stays put.
    Fixed,
}

impl BrushTarget {
    /// Every target, in the order the Brush window lists them.
    pub(crate) const ALL: [Self; 3] = [Self::Both, Self::Moving, Self::Fixed];

    /// The sides this target covers, in the order they are acted on.
    pub(crate) fn sides(self) -> &'static [AlignSide] {
        match self {
            Self::Both => &AlignSide::BOTH,
            Self::Moving => &[AlignSide::Moving],
            Self::Fixed => &[AlignSide::Fixed],
        }
    }

    /// The target that keeps aiming at the same physical mesh after the roles
    /// are traded. A marking belongs to a surface, so `Moving` follows the
    /// scan it named rather than the role it was called by.
    pub(crate) fn swapped(self) -> Self {
        match self {
            Self::Both => Self::Both,
            Self::Moving => Self::Fixed,
            Self::Fixed => Self::Moving,
        }
    }
}

/// Brush state: open flag, inverse mode, painting and automatic radii, and the
/// target scan.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AlignBrush {
    armed: bool,
    inverse: bool,
    radius_mm: f32,
    auto_radius_mm: f32,
    target: BrushTarget,
}

impl Default for AlignBrush {
    fn default() -> Self {
        Self {
            armed: false,
            inverse: false,
            radius_mm: DEFAULT_RADIUS_MM,
            auto_radius_mm: DEFAULT_AUTO_RADIUS_MM,
            target: BrushTarget::default(),
        }
    }
}

impl AlignBrush {
    /// Whether the Brush tool window is open and pointer drags are painting.
    pub(crate) fn is_armed(self) -> bool {
        self.armed
    }

    /// Open or close the brush.
    pub(crate) fn set_armed(&mut self, armed: bool) {
        self.armed = armed;
    }

    /// The mesh selection the Brush tool is aiming.
    pub(crate) fn target(self) -> BrushTarget {
        self.target
    }

    /// Select which member of the aligned pair receives strokes and commands.
    pub(crate) fn set_target(&mut self, target: BrushTarget) {
        self.target = target;
    }

    /// Keep the physical mesh selected when the user swaps moving and fixed.
    pub(crate) fn swap_target(&mut self) {
        self.target = self.target.swapped();
    }

    /// Forget a selection that referred to a scene that was cleared.
    pub(crate) fn reset_target(&mut self) {
        self.target = BrushTarget::default();
    }

    /// Whether a plain stroke clears instead of marks.
    pub(crate) fn is_inverse(self) -> bool {
        self.inverse
    }

    /// Set the standing stroke direction.
    pub(crate) fn set_inverse(&mut self, inverse: bool) {
        self.inverse = inverse;
    }

    /// Whether a stroke clears, given whether Shift is held.
    ///
    /// Shift reverses the standing mode: with inverse off it clears, with
    /// inverse on it marks.
    pub(crate) fn erases(self, shift: bool) -> bool {
        self.inverse != shift
    }

    /// Brush radius in millimetres.
    pub(crate) fn radius_mm(self) -> f32 {
        self.radius_mm
    }

    /// Set the brush radius in millimetres, clamped to the usable range.
    pub(crate) fn set_radius_mm(&mut self, radius_mm: f32) {
        self.radius_mm = clamp_radius(radius_mm, DEFAULT_RADIUS_MM);
    }

    /// Radius of the disc "Mark automatic" keeps at each arrow end.
    pub(crate) fn auto_radius_mm(self) -> f32 {
        self.auto_radius_mm
    }

    /// Set the automatic-marking radius.
    pub(crate) fn set_auto_radius_mm(&mut self, radius_mm: f32) {
        self.auto_radius_mm = clamp_radius(radius_mm, DEFAULT_AUTO_RADIUS_MM);
    }

    /// Resize from a wheel notch. `notches` is signed: up grows the brush.
    pub(crate) fn nudge_radius(&mut self, notches: f32) {
        if !notches.is_finite() {
            return;
        }
        self.set_radius_mm(self.radius_mm + notches * WHEEL_STEP_MM);
    }
}

/// Clamp a radius to [MIN_RADIUS_MM, MAX_RADIUS_MM]; non-finite input gets fallback.
fn clamp_radius(radius_mm: f32, fallback: f32) -> f32 {
    if radius_mm.is_finite() {
        radius_mm.clamp(MIN_RADIUS_MM, MAX_RADIUS_MM)
    } else {
        fallback
    }
}

#[cfg(test)]
#[path = "brush_tests.rs"]
mod tests;

