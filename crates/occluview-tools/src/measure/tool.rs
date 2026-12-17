//! Ruler and wall-thickness measurement state and the measure menu toggle policy.
//!
//! Geometry, state, and menu policy; [`crate::measure::ruler`] resolves and
//! [`crate::measure::overlay`] paints.

use glam::Vec3;

use crate::measure::ruler::{self, LinePlacement, Ruler, RulerEnd, RulerSegment};

/// Active measuring mode of the measure tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasureMode {
    /// Two clicks on the surface; a click on a drawn ruler line ends it on that line.
    Ruler,
    /// One click on a shell; local wall thickness along the inward normal.
    Thickness,
}

/// Which end of a ruler segment is referenced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RulerEndpoint {
    /// Start point of the ruler.
    A,
    /// End point of the ruler.
    B,
}

/// Reference to one draggable end of a completed ruler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RulerAnchorRef {
    /// Index of the ruler in the tool's ruler list.
    pub ruler_index: usize,
    /// Which end of that ruler is referenced.
    pub endpoint: RulerEndpoint,
}

/// Result of the wall-thickness probe along the inward normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ThicknessReading {
    /// The inward ray crossed the opposite wall: the normal chord.
    Wall {
        /// Exit point on the opposite wall, in world space.
        exit: Vec3,
        /// Measured wall thickness in millimeters.
        thickness_mm: f32,
    },
    /// The inward ray did not cross an opposite wall.
    Open,
}

/// A placed wall-thickness probe: entry point and reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThicknessProbe {
    /// Surface point where the probe was placed.
    pub entry: Vec3,
    /// Wall chord or open result of the probe.
    pub reading: ThicknessReading,
}

/// Armed mode, completed rulers, pending anchor, latest probe, and live drag state.
#[derive(Default)]
pub struct MeasureTool {
    mode: Option<MeasureMode>,
    pending: Option<Vec3>,
    rulers: Vec<Ruler>,
    probe: Option<ThicknessProbe>,
    dragged_anchor: Option<RulerAnchorRef>,
    drag_start_measurement: Option<(usize, Ruler)>,
    drag_moved: bool,
}

impl MeasureTool {
    /// Whether a measuring mode is armed.
    pub fn is_active(&self) -> bool {
        self.mode.is_some()
    }

    /// Currently armed measuring mode, if any.
    pub fn mode(&self) -> Option<MeasureMode> {
        self.mode
    }

    /// Arm `mode`, dropping a half-made pair; completed overlays stay until RMB clears.
    pub fn arm(&mut self, mode: MeasureMode) {
        self.mode = Some(mode);
        self.pending = None;
        self.dragged_anchor = None;
        self.drag_start_measurement = None;
        self.drag_moved = false;
    }

    /// Exit the tool and drop its overlays.
    pub fn disarm(&mut self) {
        self.mode = None;
        self.pending = None;
        self.rulers.clear();
        self.probe = None;
        self.dragged_anchor = None;
        self.drag_start_measurement = None;
        self.drag_moved = false;
    }

    /// Place an anchor at `point`; the second of a pair returns its length in mm.
    /// Non-finite points are refused.
    pub fn place_ruler_point(&mut self, point: Vec3) -> Option<f64> {
        if !point.is_finite() {
            return None;
        }
        match self.pending.take() {
            None => {
                self.pending = Some(point);
                None
            }
            Some(first) => {
                self.rulers.push(Ruler {
                    a: first,
                    end: RulerEnd::Point(point),
                });
                self.ruler_distance_mm(self.rulers.len() - 1)
            }
        }
    }

    /// Complete the pending pair on the line of `base`; refused when nothing is pending,
    /// `base` is missing, or the place is not finite.
    pub fn place_on_line(&mut self, base: usize, placement: LinePlacement) -> Option<f64> {
        if base >= self.rulers.len() || self.pending.is_none() {
            return None;
        }
        let end = line_end(base, placement)?;
        let from = self.pending.take()?;
        self.rulers.push(Ruler { a: from, end });
        self.ruler_distance_mm(self.rulers.len() - 1)
    }

    /// The ruler a click on `base` would place from the pending anchor.
    pub(super) fn line_preview(
        &self,
        base: usize,
        placement: LinePlacement,
    ) -> Option<RulerSegment> {
        let from = self.pending?;
        line_end(base, placement)?;
        let segments = self.ruler_segments();
        let base_segment = segments.get(base)?;
        Some(ruler::onto_line(from, base_segment, base, placement))
    }

    /// Every completed ruler resolved to world endpoints, index-aligned with the stored rulers.
    pub fn ruler_segments(&self) -> Vec<RulerSegment> {
        ruler::resolve_rulers(&self.rulers)
    }

    /// Number of completed rulers.
    pub fn ruler_count(&self) -> usize {
        self.rulers.len()
    }

    /// Resolved segment of the ruler at `ruler_index`, if present.
    pub fn ruler_segment(&self, ruler_index: usize) -> Option<RulerSegment> {
        self.ruler_segments().get(ruler_index).copied()
    }

    fn ruler_distance_mm(&self, ruler_index: usize) -> Option<f64> {
        self.ruler_segments()
            .get(ruler_index)
            .map(RulerSegment::distance_mm)
    }

    /// Store a valid thickness probe; invalid or non-finite probes are ignored.
    pub fn set_probe(&mut self, probe: ThicknessProbe) {
        let valid = probe.entry.is_finite()
            && match probe.reading {
                ThicknessReading::Wall { exit, thickness_mm } => {
                    exit.is_finite() && thickness_mm.is_finite() && thickness_mm >= 0.0
                }
                ThicknessReading::Open => true,
            };
        if !valid {
            return;
        }
        self.probe = Some(probe);
    }

    /// Drop the stored thickness probe.
    pub fn clear_probe(&mut self) {
        self.probe = None;
    }

    /// Start dragging a ruler end; an end on another ruler's line slides along it.
    pub fn begin_ruler_drag(&mut self, anchor: RulerAnchorRef) -> bool {
        let Some(start) = self.rulers.get(anchor.ruler_index).copied() else {
            return false;
        };
        self.dragged_anchor = Some(anchor);
        self.drag_start_measurement = Some((anchor.ruler_index, start));
        self.drag_moved = false;
        true
    }

    /// Whether the dragged anchor follows the pointer yet; latched after the click tolerance.
    pub fn ruler_drag_follows(&mut self, moved_past_click: bool) -> bool {
        self.drag_moved |= moved_past_click;
        self.drag_moved
    }

    /// Anchor currently being dragged, if any.
    pub fn dragged_ruler_anchor(&self) -> Option<RulerAnchorRef> {
        self.dragged_anchor
    }

    /// The base ruler of the dragged end when it lies on another ruler's line.
    pub fn dragged_line_end_base(&self) -> Option<usize> {
        let anchor = self.dragged_anchor?;
        if anchor.endpoint != RulerEndpoint::B {
            return None;
        }
        match self.rulers.get(anchor.ruler_index)?.end {
            RulerEnd::OnLine { base, .. } | RulerEnd::FootOn(base) => Some(base),
            RulerEnd::Point(_) => None,
        }
    }

    /// Move the dragged end to `point`; refused for an end on another ruler's line.
    pub fn update_ruler_drag(&mut self, point: Vec3) -> Option<f64> {
        if !point.is_finite() {
            return None;
        }
        let anchor = self.dragged_anchor?;
        let ruler = self.rulers.get_mut(anchor.ruler_index)?;
        match (anchor.endpoint, &mut ruler.end) {
            (RulerEndpoint::A, _) => ruler.a = point,
            (RulerEndpoint::B, RulerEnd::Point(b)) => *b = point,
            (RulerEndpoint::B, RulerEnd::OnLine { .. } | RulerEnd::FootOn(_)) => return None,
        }
        self.ruler_distance_mm(anchor.ruler_index)
    }

    /// Move the dragged line end to `placement` on its base line.
    pub fn update_line_end_drag(&mut self, placement: LinePlacement) -> Option<f64> {
        let base = self.dragged_line_end_base()?;
        let anchor = self.dragged_anchor?;
        let end = line_end(base, placement)?;
        self.rulers.get_mut(anchor.ruler_index)?.end = end;
        self.ruler_distance_mm(anchor.ruler_index)
    }

    /// Finish the live ruler end drag without reverting changes.
    pub fn end_ruler_drag(&mut self) {
        self.dragged_anchor = None;
        self.drag_start_measurement = None;
        self.drag_moved = false;
    }

    /// Cancel the live endpoint drag, restoring the original ruler.
    pub fn cancel_ruler_drag(&mut self) -> bool {
        self.dragged_anchor = None;
        self.drag_moved = false;
        let Some((index, start)) = self.drag_start_measurement.take() else {
            return false;
        };
        self.rulers.get_mut(index).is_some_and(|ruler| {
            let changed = *ruler != start;
            *ruler = start;
            changed
        })
    }

    /// Drop every overlay, keeping the tool armed; returns whether anything was cleared.
    pub fn clear_measurements(&mut self) -> bool {
        let had = self.pending.is_some() || !self.rulers.is_empty() || self.probe.is_some();
        self.pending = None;
        self.rulers.clear();
        self.probe = None;
        self.dragged_anchor = None;
        self.drag_start_measurement = None;
        self.drag_moved = false;
        had
    }

    /// First point of a half-made ruler pair, if any.
    pub fn pending_anchor(&self) -> Option<Vec3> {
        self.pending
    }

    pub(super) fn probe(&self) -> Option<&ThicknessProbe> {
        self.probe.as_ref()
    }
}

/// The stored end for `placement` on the line of `base`, or `None` for a non-finite place.
fn line_end(base: usize, placement: LinePlacement) -> Option<RulerEnd> {
    match placement {
        LinePlacement::At(t) => t.is_finite().then_some(RulerEnd::OnLine { base, t }),
        LinePlacement::Perpendicular => Some(RulerEnd::FootOn(base)),
    }
}

/// Next armed mode after clicking `clicked` (active toggles off), and whether to disable cut.
pub fn apply_menu_toggle(
    current: Option<MeasureMode>,
    cut_active: bool,
    clicked: MeasureMode,
) -> (Option<MeasureMode>, bool) {
    let next = if current == Some(clicked) {
        None
    } else {
        Some(clicked)
    };
    (next, next.is_some() && cut_active)
}

/// Whether the measure menu can be used: a pickable layer and no edit session.
pub fn measure_menu_enabled(has_pickable_layer: bool, edit_session_active: bool) -> bool {
    has_pickable_layer && !edit_session_active
}

#[cfg(test)]
mod tests;
