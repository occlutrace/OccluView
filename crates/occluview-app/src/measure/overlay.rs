//! Paints viewport measurements: rulers, rulers ending on a line, and the
//! wall-thickness probe. Chrome draws without a depth test; anchors reproject
//! through the live camera each frame.

use eframe::egui;
use glam::Vec3;
use occluview_core::Camera;

use crate::app_settings::{RulerLineAngle, UnitDisplay};
use crate::cut::cut_geometry::closest_param_on_segment;
use crate::i18n::catalog::NumberFormat;
use crate::i18n::{LocaleManager, MessageId};
use crate::measure::measure_draw::{self, LABEL_LIFT_PX};
use crate::measure::measure_ruler::{self, LinePlacement, RulerSegment};
use crate::measure::measure_tool::{
    format_angle, format_length, MeasureTool, RulerAnchorRef, RulerEndpoint, ThicknessProbe,
    ThicknessReading,
};
use crate::ui::ui_theme;
use crate::viewer::{project_world_to_viewport, viewport_ray};

/// Pointer distance that grabs a ruler end for dragging.
const RULER_ANCHOR_GRAB_RADIUS_PX: f32 = 10.0;

/// Pointer distance that ends the pending ruler on a drawn line. Tighter than the
/// anchor grab radius, so an end stays a drag handle.
const RULER_LINE_SNAP_PX: f32 = 6.0;

/// A free angle within this of 90 degrees (inclusive) gets the right-angle mark.
const SQUARE_TOLERANCE_DEG: f64 = 0.05;

/// Catalog key naming a [`RulerLineAngle`] choice.
pub(crate) const fn ruler_line_angle_key(angle: RulerLineAngle) -> MessageId {
    match angle {
        RulerLineAngle::Free => crate::i18n::message_id!("measure-line-angle-free"),
        RulerLineAngle::Perpendicular => crate::i18n::message_id!("measure-line-angle-right"),
    }
}

/// Paint every live measurement overlay.
#[expect(clippy::too_many_arguments, reason = "a painter, a camera, a viewport rect, the tool, its unit, the hover pointer, its line angle and the locale")]
pub(crate) fn paint_measurements(
    painter: &egui::Painter,
    camera: &Camera,
    viewport_rect: egui::Rect,
    tool: &MeasureTool,
    unit: UnitDisplay,
    hover: Option<egui::Pos2>,
    line_angle: RulerLineAngle,
    locale: &LocaleManager,
) {
    let segments = tool.ruler_segments();
    let rulers = RulerPainter {
        painter,
        project: |point| project_world_to_viewport(camera, viewport_rect, point).map(|(p, _)| p),
        segments: &segments,
        unit,
        number_format: locale.number_format(),
    };
    let preview = hover
        .and_then(|pointer| ruler_line_target(camera, viewport_rect, tool, pointer, line_angle))
        .and_then(|(base, placement)| tool.line_preview(base, placement));
    for (index, segment) in segments.iter().enumerate() {
        // A ruler ending on this line: move the label to the far side.
        let crossing = segments
            .iter()
            .chain(&preview)
            .find(|other| other.foot.is_some_and(|foot| foot.base == index))
            .and_then(|other| (rulers.project)(other.a));
        rulers.ruler(segment, crossing);
    }
    if let Some(pending) = tool.pending_anchor() {
        if let Some(anchor) = (rulers.project)(pending) {
            match preview {
                Some(preview) => rulers.on_line(&preview, true),
                None => {
                    if let Some(hover) = hover {
                        measure_draw::rubber_band(painter, anchor, hover);
                    }
                }
            }
            measure_draw::anchor_dot(painter, anchor);
        }
    }
    if let Some(probe) = tool.probe() {
        paint_probe(painter, camera, viewport_rect, probe, unit, locale);
    }
}

/// The ruler end at most [`RULER_ANCHOR_GRAB_RADIUS_PX`] from `pointer`, nearest first, or `None`.
pub(crate) fn ruler_anchor_at(
    camera: &Camera,
    viewport_rect: egui::Rect,
    tool: &MeasureTool,
    pointer: egui::Pos2,
) -> Option<RulerAnchorRef> {
    let radius_sq = RULER_ANCHOR_GRAB_RADIUS_PX * RULER_ANCHOR_GRAB_RADIUS_PX;
    let mut closest: Option<(f32, RulerAnchorRef)> = None;
    for (ruler_index, segment) in tool.ruler_segments().iter().enumerate() {
        for (endpoint, point) in [(RulerEndpoint::A, segment.a), (RulerEndpoint::B, segment.b)] {
            let Some((screen, depth)) = project_world_to_viewport(camera, viewport_rect, point)
            else {
                continue;
            };
            if depth <= 0.0 {
                continue;
            }
            let distance_sq = screen.distance_sq(pointer);
            if distance_sq <= radius_sq && closest.is_none_or(|(best, _)| distance_sq < best) {
                closest = Some((
                    distance_sq,
                    RulerAnchorRef {
                        ruler_index,
                        endpoint,
                    },
                ));
            }
        }
    }
    closest.map(|(_, anchor)| anchor)
}

/// Where a click at `pointer` would end the pending ruler, or `None`. Needs a pending anchor.
pub(crate) fn ruler_line_target(
    camera: &Camera,
    viewport_rect: egui::Rect,
    tool: &MeasureTool,
    pointer: egui::Pos2,
    line_angle: RulerLineAngle,
) -> Option<(usize, LinePlacement)> {
    tool.pending_anchor()?;
    if ruler_anchor_at(camera, viewport_rect, tool, pointer).is_some() {
        return None;
    }
    let base = ruler_line_index_under(camera, viewport_rect, tool, pointer)?;
    let base_segment = tool.ruler_segment(base)?;
    let placement = line_placement(camera, viewport_rect, &base_segment, pointer, line_angle)?;
    Some((base, placement))
}

/// Where a ruler ending on `base` meets it; `None` when the line is seen end-on or missed.
pub(crate) fn line_placement(
    camera: &Camera,
    viewport_rect: egui::Rect,
    base: &RulerSegment,
    pointer: egui::Pos2,
    line_angle: RulerLineAngle,
) -> Option<LinePlacement> {
    match line_angle {
        RulerLineAngle::Perpendicular => Some(LinePlacement::Perpendicular),
        RulerLineAngle::Free => {
            let (origin, direction) = viewport_ray(camera, viewport_rect, pointer)?;
            measure_ruler::line_place_under_ray(base.a, base.b, origin, direction)
                .map(LinePlacement::At)
        }
    }
}

/// The drawn ruler line within [`RULER_LINE_SNAP_PX`] of `pointer`, nearest first.
fn ruler_line_index_under(
    camera: &Camera,
    viewport_rect: egui::Rect,
    tool: &MeasureTool,
    pointer: egui::Pos2,
) -> Option<usize> {
    let mut closest: Option<(f32, usize)> = None;
    for (index, segment) in tool.ruler_segments().iter().enumerate() {
        let a = project_world_to_viewport(camera, viewport_rect, segment.a);
        let b = project_world_to_viewport(camera, viewport_rect, segment.b);
        let (Some((a, depth_a)), Some((b, depth_b))) = (a, b) else {
            continue;
        };
        if depth_a <= 0.0 || depth_b <= 0.0 {
            continue;
        }
        let distance = closest_param_on_segment(pointer, a, b)
            .1
            .sqrt();
        if distance <= RULER_LINE_SNAP_PX && closest.is_none_or(|(best, _)| distance < best) {
            closest = Some((distance, index));
        }
    }
    closest.map(|(_, index)| index)
}

#[derive(Clone, Copy)]
struct ProjectedLineRuler {
    start: egui::Pos2,
    end: egui::Pos2,
    base_a: egui::Pos2,
    base_b: egui::Pos2,
}

/// Everything a ruler needs to paint: painter, projection, segments, unit, number format.
struct RulerPainter<'a, P> {
    painter: &'a egui::Painter,
    project: P,
    segments: &'a [RulerSegment],
    unit: UnitDisplay,
    number_format: NumberFormat,
}

impl<P: Fn(Vec3) -> Option<egui::Pos2>> RulerPainter<'_, P> {
    /// One completed ruler, with its length chip beside `crossing` when set.
    fn ruler(&self, segment: &RulerSegment, crossing: Option<egui::Pos2>) {
        if segment.foot.is_some() {
            self.on_line(segment, false);
            return;
        }
        let (Some(a), Some(b)) = ((self.project)(segment.a), (self.project)(segment.b)) else {
            return;
        };
        measure_draw::segment(self.painter, a, b);
        measure_draw::anchor_dot(self.painter, a);
        measure_draw::anchor_dot(self.painter, b);
        let label = format_length(segment.distance_mm(), self.unit, self.number_format);
        if crossing.is_some() {
            measure_draw::label_chip_beside(self.painter, a, b, &label, crossing);
            return;
        }
        #[expect(
            clippy::manual_midpoint,
            reason = "preserve established label-pixel output"
        )]
        let mid = egui::pos2((a.x + b.x) * 0.5, (a.y + b.y) * 0.5 - LABEL_LIFT_PX);
        measure_draw::label_chip(
            self.painter,
            mid,
            &label,
            ui_theme::ThemeTokens::from_painter(self.painter).text(),
        );
    }

    /// A ruler ending on another ruler's line. `preview` draws it dashed with a bare end dot.
    fn on_line(&self, ruler: &RulerSegment, preview: bool) {
        let painter = self.painter;
        let project = &self.project;
        let (Some(start), Some(end)) = (project(ruler.a), project(ruler.b)) else {
            return;
        };
        let base = ruler
            .foot
            .and_then(|foot| Some((foot, self.segments.get(foot.base)?)));
        let mut angle_label = None;
        if let Some((foot, base)) = base {
            if let (Some(base_a), Some(base_b)) = (project(base.a), project(base.b)) {
                if foot.t < 0.0 {
                    measure_draw::extension(painter, base_a, end);
                } else if foot.t > 1.0 {
                    measure_draw::extension(painter, base_b, end);
                }
                let screen = ProjectedLineRuler {
                    start,
                    end,
                    base_a,
                    base_b,
                };
                angle_label = self.angle_at_end(ruler, foot, base, screen);
            }
        }
        if preview {
            measure_draw::rubber_band(painter, start, end);
            measure_draw::accent_dot(painter, end);
        } else {
            measure_draw::segment(painter, start, end);
            measure_draw::anchor_dot(painter, start);
            measure_draw::anchor_dot(painter, end);
        }
        // The length goes on the other side of the segment from the angle.
        measure_draw::label_chip_beside(
            painter,
            start,
            end,
            &format_length(ruler.distance_mm(), self.unit, self.number_format),
            angle_label,
        );
    }

    /// The angle mark where `ruler` meets its base. Returns where the value was labelled.
    fn angle_at_end(
        &self,
        ruler: &RulerSegment,
        foot: measure_ruler::RulerFoot,
        base: &RulerSegment,
        screen: ProjectedLineRuler,
    ) -> Option<egui::Pos2> {
        let ProjectedLineRuler {
            start,
            end,
            base_a,
            base_b,
        } = screen;
        let painter = self.painter;
        let square = foot.perpendicular
            || foot
                .angle_deg
                .is_some_and(|angle| (angle - 90.0).abs() <= SQUARE_TOLERANCE_DEG);
        let mut along = base_b - base_a;
        if square {
            // Turn the mark toward the base's middle, where the line is drawn.
            if (base_a.lerp(base_b, 0.5) - end).dot(along) < 0.0 {
                along = -along;
            }
            measure_draw::right_angle_mark(painter, end, along, start - end);
            if foot.perpendicular {
                return None;
            }
        } else if (ruler.a - ruler.b).dot(base.b - base.a) < 0.0 {
            // Open the angle toward the half of the line the ruler leans over.
            along = -along;
        }
        let angle = foot.angle_deg?;
        let label_at = if square {
            measure_draw::angle_label_anchor(end, along, start - end)
        } else {
            measure_draw::angle_arc(painter, end, along, start - end)
        }?;
        measure_draw::label_chip(
            painter,
            label_at,
            &format_angle(angle, self.number_format),
            ui_theme::ThemeTokens::from_painter(painter).text(),
        );
        Some(label_at)
    }
}

/// The thickness probe: entry marker, wall chord, and a label that reads "open" with no exit.
#[allow(
    clippy::too_many_arguments,
    reason = "a painter, a camera, a viewport rect, the probe, its unit and the locale"
)]
fn paint_probe(
    painter: &egui::Painter,
    camera: &Camera,
    viewport_rect: egui::Rect,
    probe: &ThicknessProbe,
    unit: UnitDisplay,
    locale: &LocaleManager,
) {
    let Some((entry, _)) = project_world_to_viewport(camera, viewport_rect, probe.entry) else {
        return;
    };
    let label_anchor = egui::pos2(entry.x, entry.y - LABEL_LIFT_PX);
    match probe.reading {
        ThicknessReading::Wall { exit, thickness_mm } => {
            let label = format_length(f64::from(thickness_mm), unit, locale.number_format());
            if let Some((exit_px, _)) = project_world_to_viewport(camera, viewport_rect, exit) {
                measure_draw::thickness_ray(painter, entry, exit_px, &label);
            } else {
                measure_draw::anchor_dot(painter, entry);
                measure_draw::label_chip(
                    painter,
                    label_anchor,
                    &label,
                    ui_theme::ThemeTokens::from_painter(painter).text(),
                );
            }
        }
        ThicknessReading::Open => {
            measure_draw::anchor_dot(painter, entry);
            measure_draw::label_chip(
                painter,
                label_anchor,
                &locale.tr(crate::i18n::message_id!("measure-open-no-opposite-wall")),
                ui_theme::ThemeTokens::from_painter(painter).text_weak(),
            );
        }
    }
}

#[cfg(test)]
#[path = "overlay_tests.rs"]
mod tests;
