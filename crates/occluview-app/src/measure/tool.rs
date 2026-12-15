//! Ruler and wall-thickness measurement state.
//!
//! Geometry and state only; [`crate::measure::measure_ruler`] draws the segments.

use glam::Vec3;

use crate::app_settings::UnitDisplay;
use crate::i18n::catalog::NumberFormat;
use crate::measure::measure_ruler::{
    self, LinePlacement, Ruler, RulerEnd, RulerSegment,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MeasureMode {
    /// Two clicks on the surface; a click on a drawn ruler line ends it on that line.
    Ruler,
    /// One click on a shell; local wall thickness along the inward normal.
    Thickness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RulerEndpoint {
    A,
    B,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RulerAnchorRef {
    pub(crate) ruler_index: usize,
    pub(crate) endpoint: RulerEndpoint,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ThicknessReading {
    /// The inward ray crossed the opposite wall: the normal chord.
    Wall { exit: Vec3, thickness_mm: f32 },
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ThicknessProbe {
    pub(crate) entry: Vec3,
    pub(crate) reading: ThicknessReading,
}

/// At most one armed mode, the completed rulers, the pending anchor, and the latest probe.
#[derive(Default)]
pub(crate) struct MeasureTool {
    mode: Option<MeasureMode>,
    pending: Option<Vec3>,
    rulers: Vec<Ruler>,
    probe: Option<ThicknessProbe>,
    dragged_anchor: Option<RulerAnchorRef>,
    drag_start_measurement: Option<(usize, Ruler)>,
    drag_moved: bool,
}

impl MeasureTool {
    pub(crate) fn is_active(&self) -> bool {
        self.mode.is_some()
    }

    pub(crate) fn mode(&self) -> Option<MeasureMode> {
        self.mode
    }

    /// Arm `mode`, dropping a half-made pair; completed overlays stay until RMB clears.
    pub(crate) fn arm(&mut self, mode: MeasureMode) {
        self.mode = Some(mode);
        self.pending = None;
        self.dragged_anchor = None;
        self.drag_start_measurement = None;
    }

    /// Exit the tool and drop its overlays.
    pub(crate) fn disarm(&mut self) {
        self.mode = None;
        self.pending = None;
        self.rulers.clear();
        self.probe = None;
        self.dragged_anchor = None;
        self.drag_start_measurement = None;
    }

    /// Place an anchor at `point`; the second of a pair returns its length in mm.
    /// Non-finite points are refused.
    pub(crate) fn place_ruler_point(&mut self, point: Vec3) -> Option<f64> {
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
    pub(crate) fn place_on_line(&mut self, base: usize, placement: LinePlacement) -> Option<f64> {
        if base >= self.rulers.len() || self.pending.is_none() {
            return None;
        }
        let end = line_end(base, placement)?;
        let from = self.pending.take()?;
        self.rulers.push(Ruler { a: from, end });
        self.ruler_distance_mm(self.rulers.len() - 1)
    }

    /// The ruler a click on `base` would place from the pending anchor.
    pub(crate) fn line_preview(
        &self,
        base: usize,
        placement: LinePlacement,
    ) -> Option<RulerSegment> {
        let from = self.pending?;
        line_end(base, placement)?;
        let segments = self.ruler_segments();
        let base_segment = segments.get(base)?;
        Some(measure_ruler::onto_line(
            from,
            base_segment,
            base,
            placement,
        ))
    }

    /// Every completed ruler resolved to world endpoints, index-aligned with the stored rulers.
    pub(crate) fn ruler_segments(&self) -> Vec<RulerSegment> {
        measure_ruler::resolve_rulers(&self.rulers)
    }

    pub(crate) fn ruler_count(&self) -> usize {
        self.rulers.len()
    }

    pub(crate) fn ruler_segment(&self, ruler_index: usize) -> Option<RulerSegment> {
        self.ruler_segments().get(ruler_index).copied()
    }

    fn ruler_distance_mm(&self, ruler_index: usize) -> Option<f64> {
        self.ruler_segments()
            .get(ruler_index)
            .map(RulerSegment::distance_mm)
    }

    pub(crate) fn set_probe(&mut self, probe: ThicknessProbe) {
        self.probe = Some(probe);
    }

    pub(crate) fn clear_probe(&mut self) {
        self.probe = None;
    }

    /// Start dragging a ruler end; an end on another ruler's line slides along it.
    pub(crate) fn begin_ruler_drag(&mut self, anchor: RulerAnchorRef) -> bool {
        let Some(start) = self.rulers.get(anchor.ruler_index).copied() else {
            return false;
        };
        self.dragged_anchor = Some(anchor);
        self.drag_start_measurement = Some((anchor.ruler_index, start));
        self.drag_moved = false;
        true
    }

    /// Whether the dragged anchor follows the pointer yet; latched after the click tolerance.
    pub(crate) fn ruler_drag_follows(&mut self, moved_past_click: bool) -> bool {
        self.drag_moved |= moved_past_click;
        self.drag_moved
    }

    pub(crate) fn dragged_ruler_anchor(&self) -> Option<RulerAnchorRef> {
        self.dragged_anchor
    }

    /// The base ruler of the dragged end when it lies on another ruler's line.
    pub(crate) fn dragged_line_end_base(&self) -> Option<usize> {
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
    pub(crate) fn update_ruler_drag(&mut self, point: Vec3) -> Option<f64> {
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
    pub(crate) fn update_line_end_drag(&mut self, placement: LinePlacement) -> Option<f64> {
        let base = self.dragged_line_end_base()?;
        let anchor = self.dragged_anchor?;
        let end = line_end(base, placement)?;
        self.rulers.get_mut(anchor.ruler_index)?.end = end;
        self.ruler_distance_mm(anchor.ruler_index)
    }

    pub(crate) fn end_ruler_drag(&mut self) {
        self.dragged_anchor = None;
        self.drag_start_measurement = None;
        self.drag_moved = false;
    }

    /// Cancel the live endpoint drag, restoring the original ruler.
    pub(crate) fn cancel_ruler_drag(&mut self) -> bool {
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
    pub(crate) fn clear_measurements(&mut self) -> bool {
        let had = self.pending.is_some() || !self.rulers.is_empty() || self.probe.is_some();
        self.pending = None;
        self.rulers.clear();
        self.probe = None;
        self.dragged_anchor = None;
        self.drag_start_measurement = None;
        self.drag_moved = false;
        had
    }

    pub(crate) fn pending_anchor(&self) -> Option<Vec3> {
        self.pending
    }

    pub(crate) fn probe(&self) -> Option<&ThicknessProbe> {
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

/// `73.4°`: the angle to one decimal; non-finite reads `n/a`.
pub(crate) fn format_angle(degrees: f64, number_format: NumberFormat) -> String {
    if degrees.is_finite() {
        format!("{}°", number_format.decimal(degrees, 1))
    } else {
        "n/a".to_string()
    }
}

/// Next armed mode after clicking `clicked` (active toggles off), and whether to disable cut.
pub(crate) fn apply_menu_toggle(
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

pub(crate) fn measure_menu_enabled(has_pickable_layer: bool, edit_session_active: bool) -> bool {
    has_pickable_layer && !edit_session_active
}

/// `12.34 mm`, two decimals; non-finite reads `n/a`.
pub(crate) fn format_mm(mm: f64, number_format: NumberFormat) -> String {
    if mm.is_finite() {
        format!("{} mm", number_format.decimal(mm, 2))
    } else {
        "n/a".to_string()
    }
}

/// A length in the operator's chosen unit; non-finite reads `n/a`.
pub(crate) fn format_length(
    mm: f64,
    unit: UnitDisplay,
    number_format: NumberFormat,
) -> String {
    match unit {
        UnitDisplay::Millimeters => format_mm(mm, number_format),
        UnitDisplay::Inches => {
            if mm.is_finite() {
                format!("{} in", number_format.decimal(mm / 25.4, 3))
            } else {
                "n/a".to_string()
            }
        }
    }
}

#[cfg(test)]
#[path = "tool_tests.rs"]
mod tests;
