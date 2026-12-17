//! Exclusion-brush state: armed flag, stroke and auto-mark radii, erase mode, and target scan.

use crate::align::markings::AlignSide;

/// Minimum align-brush radius in millimeters.
pub(in crate::align) const MIN_RADIUS_MM: f32 = 0.1;

/// Maximum align-brush radius in millimeters.
pub(in crate::align) const MAX_RADIUS_MM: f32 = 20.0;

/// Default align-brush radius in millimeters.
const DEFAULT_RADIUS_MM: f32 = 1.5;

/// Default automatic align-brush radius in millimeters.
const DEFAULT_AUTO_RADIUS_MM: f32 = 3.0;

/// Radius change per wheel notch in millimeters.
const WHEEL_STEP_MM: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrushTarget {
    #[default]
    Both,
    Moving,
    Fixed,
}

impl BrushTarget {
    pub(in crate::align) const ALL: [Self; 3] = [Self::Both, Self::Moving, Self::Fixed];

    pub fn sides(self) -> &'static [AlignSide] {
        match self {
            Self::Both => &AlignSide::BOTH,
            Self::Moving => &[AlignSide::Moving],
            Self::Fixed => &[AlignSide::Fixed],
        }
    }

    fn swapped(self) -> Self {
        match self {
            Self::Both => Self::Both,
            Self::Moving => Self::Fixed,
            Self::Fixed => Self::Moving,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AlignBrush {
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
    pub fn is_armed(self) -> bool {
        self.armed
    }

    pub fn set_armed(&mut self, armed: bool) {
        self.armed = armed;
    }

    pub fn target(self) -> BrushTarget {
        self.target
    }

    pub(in crate::align) fn set_target(&mut self, target: BrushTarget) {
        self.target = target;
    }

    pub fn swap_target(&mut self) {
        self.target = self.target.swapped();
    }

    pub fn reset_target(&mut self) {
        self.target = BrushTarget::default();
    }

    pub(in crate::align) fn is_inverse(self) -> bool {
        self.inverse
    }

    pub(in crate::align) fn set_inverse(&mut self, inverse: bool) {
        self.inverse = inverse;
    }

    /// Whether a stroke clears; Shift reverses the standing mode.
    pub fn erases(self, shift: bool) -> bool {
        self.inverse != shift
    }

    pub fn radius_mm(self) -> f32 {
        self.radius_mm
    }

    pub fn set_radius_mm(&mut self, radius_mm: f32) {
        self.radius_mm = clamp_radius(radius_mm, DEFAULT_RADIUS_MM);
    }

    pub fn auto_radius_mm(self) -> f32 {
        self.auto_radius_mm
    }

    pub(in crate::align) fn set_auto_radius_mm(&mut self, radius_mm: f32) {
        self.auto_radius_mm = clamp_radius(radius_mm, DEFAULT_AUTO_RADIUS_MM);
    }

    pub fn nudge_radius(&mut self, notches: f32) {
        if !notches.is_finite() {
            return;
        }
        self.set_radius_mm(self.radius_mm + notches * WHEEL_STEP_MM);
    }
}

fn clamp_radius(radius_mm: f32, fallback: f32) -> f32 {
    if radius_mm.is_finite() {
        radius_mm.clamp(MIN_RADIUS_MM, MAX_RADIUS_MM)
    } else {
        fallback
    }
}

#[cfg(test)]
mod tests;
