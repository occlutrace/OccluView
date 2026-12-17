//! Viewport axis triad and its snap targets.

use eframe::egui;
#[cfg(test)]
use glam::Vec3;
use occluview_core::{Camera, CameraAxisView};

use crate::settings::ViewportBackground;
use crate::ui::palette;

/// Arm length in pixels.
const AXIS_GIZMO_ARM_PX: f32 = 36.0;

/// Square footprint of the axis gizmo hit area in points.
const AXIS_GIZMO_FOOTPRINT_PX: f32 = 96.0;

/// Margin from viewport edges to the axis gizmo in points.
const AXIS_GIZMO_MARGIN_PX: f32 = 14.0;

/// Hit radius around each axis endpoint in points.
const AXIS_GIZMO_HIT_RADIUS_PX: f32 = 10.0;

/// Length of each axis arrowhead in points.
const AXIS_GIZMO_ARROW_PX: f32 = 7.0;

/// Opacity of negative axes on a dark viewport.
const NEGATIVE_AXIS_OPACITY_DARK: f32 = 0.62;

/// Opacity of negative axes on a light viewport.
const NEGATIVE_AXIS_OPACITY_LIGHT: f32 = 0.48;

/// Line width of a hovered axis, in points.
const HOVERED_AXIS_WIDTH_PX: f32 = 2.75;

/// Line width of a negative axis, in points.
const NEGATIVE_AXIS_WIDTH_PX: f32 = 1.25;

/// Shadow widening added around each axis line, in points.
const AXIS_SHADOW_EXTRA_PX: f32 = 1.5;

/// Brightness multiplier of a hovered arrowhead.
const HOVERED_ARROW_BRIGHTNESS: f32 = 1.12;

/// Endpoint radius of a hovered negative axis, in points.
const HOVERED_NEGATIVE_DOT_RADIUS_PX: f32 = 3.5;

/// Endpoint radius of a negative axis, in points.
const NEGATIVE_DOT_RADIUS_PX: f32 = 2.5;

/// Gap between an arrow tip and its axis label, in points.
const AXIS_LABEL_GAP_PX: f32 = 7.0;

/// Font size of a hovered axis label, in points.
const HOVERED_AXIS_LABEL_PX: f32 = 11.5;

/// Font size of an axis label, in points.
const AXIS_LABEL_PX: f32 = 10.5;

/// Hub radius, in points.
const HUB_RADIUS_PX: f32 = 2.75;

/// Hub stroke width, in points.
const HUB_STROKE_PX: f32 = 0.75;

/// Arrowhead width as a fraction of its length.
const ARROWHEAD_WIDTH_RATIO: f32 = 0.62;

/// Arrowhead outline stroke width, in points.
const ARROWHEAD_STROKE_PX: f32 = 0.75;

/// Vertical room the triad needs above the Section panel.
pub const AXIS_GIZMO_LIFT_RESERVE_PX: f32 =
    AXIS_GIZMO_MARGIN_PX + AXIS_GIZMO_FOOTPRINT_PX + crate::ui::theme::metrics::SPACE_M;

#[derive(Clone, Copy, Debug)]
struct AxisGizmoMarker {
    axis: CameraAxisView,
    endpoint: egui::Pos2,
    depth: f32,
    projected_length: f32,
}

#[derive(Clone, Copy)]
struct AxisGizmoPalette {
    shadow: egui::Color32,
    hub_fill: egui::Color32,
    hub_stroke: egui::Color32,
    label: egui::Color32,
    negative_axis_opacity: f32,
}

fn axis_gizmo_palette(background: ViewportBackground) -> AxisGizmoPalette {
    if background.is_dark() {
        AxisGizmoPalette {
            shadow: palette::AXIS_GIZMO_SHADOW_DARK,
            hub_fill: palette::AXIS_GIZMO_HUB_FILL_DARK,
            hub_stroke: palette::AXIS_GIZMO_HUB_STROKE_DARK,
            label: palette::AXIS_GIZMO_LABEL_DARK,
            negative_axis_opacity: NEGATIVE_AXIS_OPACITY_DARK,
        }
    } else {
        AxisGizmoPalette {
            shadow: palette::AXIS_GIZMO_SHADOW_LIGHT,
            hub_fill: palette::AXIS_GIZMO_HUB_FILL_LIGHT,
            hub_stroke: palette::AXIS_GIZMO_HUB_STROKE_LIGHT,
            label: palette::AXIS_GIZMO_LABEL_LIGHT,
            negative_axis_opacity: NEGATIVE_AXIS_OPACITY_LIGHT,
        }
    }
}

/// One frame of viewport state for painting and hit-testing the axis triad.
pub struct AxisGizmoInput<'a> {
    pub ui: &'a egui::Ui,
    pub image_rect: egui::Rect,
    pub camera: &'a Camera,
    pub response: &'a egui::Response,
    pub avoid: Option<egui::Rect>,
    pub background: ViewportBackground,
}

/// Paints the triad; returns the snapped axis for a primary click near an endpoint.
pub fn paint_axis_gizmo(input: AxisGizmoInput<'_>) -> Option<CameraAxisView> {
    let AxisGizmoInput {
        ui,
        image_rect,
        camera,
        response,
        avoid,
        background,
    } = input;
    let (center, mut markers) = axis_gizmo_markers(camera, image_rect, avoid)?;
    let hovered = response
        .hover_pos()
        .and_then(|pointer| axis_gizmo_hit(&markers, center, pointer));
    if hovered.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let palette = axis_gizmo_palette(background);
    let painter = ui.painter();
    markers.sort_by(|left, right| left.depth.total_cmp(&right.depth));
    for marker in &markers {
        paint_axis_marker(painter, marker, center, hovered, &palette);
    }
    paint_axis_hub(painter, center, palette);

    if response.clicked_by(egui::PointerButton::Primary) {
        return response
            .interact_pointer_pos()
            .and_then(|pointer| axis_gizmo_hit(&markers, center, pointer));
    }
    None
}

fn paint_axis_marker(
    painter: &egui::Painter,
    marker: &AxisGizmoMarker,
    center: egui::Pos2,
    hovered: Option<CameraAxisView>,
    palette: &AxisGizmoPalette,
) {
    let delta = marker.endpoint - center;
    let length = delta.length();
    if length <= f32::EPSILON {
        return;
    }
    let direction = delta / length;
    let is_hovered = hovered == Some(marker.axis);
    let is_positive = matches!(
        marker.axis,
        CameraAxisView::PositiveX | CameraAxisView::PositiveY | CameraAxisView::PositiveZ
    );
    let axis_color = axis_gizmo_color(marker.axis);
    let color = axis_marker_color(axis_color, is_positive, palette.negative_axis_opacity);
    let width = axis_marker_width(is_hovered, is_positive);
    painter.line_segment(
        [center, marker.endpoint],
        egui::Stroke::new(width + AXIS_SHADOW_EXTRA_PX, palette.shadow),
    );
    painter.line_segment([center, marker.endpoint], egui::Stroke::new(width, color));

    if is_positive {
        paint_arrowhead(
            painter,
            marker.endpoint,
            direction,
            if is_hovered {
                axis_color.gamma_multiply(HOVERED_ARROW_BRIGHTNESS)
            } else {
                axis_color
            },
            palette.shadow,
        );
        let label_font_px = if is_hovered {
            HOVERED_AXIS_LABEL_PX
        } else {
            AXIS_LABEL_PX
        };
        let label_color = if is_hovered {
            axis_color
        } else {
            palette.label
        };
        paint_axis_label(
            painter,
            marker.endpoint + direction * AXIS_LABEL_GAP_PX,
            marker.axis.label(),
            label_font_px,
            label_color,
        );
    } else {
        painter.circle_filled(
            marker.endpoint,
            if is_hovered {
                HOVERED_NEGATIVE_DOT_RADIUS_PX
            } else {
                NEGATIVE_DOT_RADIUS_PX
            },
            color,
        );
    }
}

fn axis_marker_color(
    axis_color: egui::Color32,
    is_positive: bool,
    negative_axis_opacity: f32,
) -> egui::Color32 {
    if is_positive {
        return axis_color;
    }
    axis_color.gamma_multiply(negative_axis_opacity)
}

fn axis_marker_width(is_hovered: bool, is_positive: bool) -> f32 {
    if is_hovered {
        HOVERED_AXIS_WIDTH_PX
    } else if is_positive {
        2.0
    } else {
        NEGATIVE_AXIS_WIDTH_PX
    }
}

/// Labels on both ends would collide, so only positive ends carry text.
fn paint_axis_label(
    painter: &egui::Painter,
    position: egui::Pos2,
    text: &str,
    font_px: f32,
    color: egui::Color32,
) {
    painter.text(
        position,
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(font_px),
        color,
    );
}

fn paint_axis_hub(painter: &egui::Painter, center: egui::Pos2, palette: AxisGizmoPalette) {
    painter.circle_filled(
        center,
        crate::ui::theme::metrics::RADIUS_CELL_PX,
        palette.shadow,
    );
    painter.circle_filled(center, HUB_RADIUS_PX, palette.hub_fill);
    painter.circle_stroke(
        center,
        HUB_RADIUS_PX,
        egui::Stroke::new(HUB_STROKE_PX, palette.hub_stroke),
    );
}

fn paint_arrowhead(
    painter: &egui::Painter,
    tip: egui::Pos2,
    direction: egui::Vec2,
    fill: egui::Color32,
    shadow: egui::Color32,
) {
    let perpendicular = egui::vec2(-direction.y, direction.x);
    let base = tip - direction * AXIS_GIZMO_ARROW_PX;
    let width = AXIS_GIZMO_ARROW_PX * ARROWHEAD_WIDTH_RATIO;
    let triangle = vec![
        tip,
        base + perpendicular * width,
        base - perpendicular * width,
    ];
    painter.add(egui::Shape::convex_polygon(
        triangle.clone(),
        shadow,
        egui::Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        triangle,
        fill,
        egui::Stroke::new(ARROWHEAD_STROKE_PX, shadow),
    ));
}

fn axis_gizmo_markers(
    camera: &Camera,
    viewport: egui::Rect,
    avoid: Option<egui::Rect>,
) -> Option<(egui::Pos2, Vec<AxisGizmoMarker>)> {
    let (right, up, forward) = super::camera::view_basis(camera)?;
    let center = axis_gizmo_center(viewport, avoid);
    let eye_direction = -forward;
    let markers = CameraAxisView::ALL
        .into_iter()
        .map(|axis| {
            let direction = axis.direction();
            let projected = egui::vec2(direction.dot(right), -direction.dot(up));
            AxisGizmoMarker {
                axis,
                endpoint: center + projected * AXIS_GIZMO_ARM_PX,
                depth: direction.dot(eye_direction),
                projected_length: projected.length() * AXIS_GIZMO_ARM_PX,
            }
        })
        .collect();
    Some((center, markers))
}

/// Front-most axis endpoint within the hit radius of `pointer`.
fn axis_gizmo_hit(
    markers: &[AxisGizmoMarker],
    center: egui::Pos2,
    pointer: egui::Pos2,
) -> Option<CameraAxisView> {
    markers
        .iter()
        .filter(|marker| marker.projected_length > AXIS_GIZMO_HIT_RADIUS_PX * 0.5)
        .filter(|marker| marker.endpoint.distance(pointer) <= AXIS_GIZMO_HIT_RADIUS_PX)
        .max_by(|left, right| left.depth.total_cmp(&right.depth))
        .map(|marker| marker.axis)
        .filter(|_| pointer.distance(center) > AXIS_GIZMO_HIT_RADIUS_PX)
}

/// Painted footprint of the triad.
pub fn axis_gizmo_footprint_for(viewport: egui::Rect, avoid: Option<egui::Rect>) -> egui::Rect {
    egui::Rect::from_center_size(
        axis_gizmo_center(viewport, avoid),
        egui::vec2(AXIS_GIZMO_FOOTPRINT_PX, AXIS_GIZMO_FOOTPRINT_PX),
    )
}

fn axis_gizmo_center(viewport: egui::Rect, avoid: Option<egui::Rect>) -> egui::Pos2 {
    if !viewport.is_finite() {
        return egui::Pos2::ZERO;
    }
    let avoid = avoid.filter(egui::Rect::is_finite);
    let half = AXIS_GIZMO_FOOTPRINT_PX * 0.5;
    let inset_x = (AXIS_GIZMO_MARGIN_PX + half).min(viewport.width() * 0.5);
    let inset_y = (AXIS_GIZMO_MARGIN_PX + half).min(viewport.height() * 0.5);
    let x = viewport.right() - inset_x;
    let bottom_home = viewport.bottom() - inset_y;
    let y = avoid.map_or(bottom_home, |panel| {
        (panel.top() - crate::ui::theme::metrics::SPACE_M - half)
            .clamp(viewport.top() + inset_y, bottom_home)
    });
    egui::pos2(x, y)
}

fn axis_gizmo_color(axis: CameraAxisView) -> egui::Color32 {
    match axis {
        CameraAxisView::PositiveX | CameraAxisView::NegativeX => palette::AXIS_GIZMO_X,
        CameraAxisView::PositiveY | CameraAxisView::NegativeY => palette::AXIS_GIZMO_Y,
        CameraAxisView::PositiveZ | CameraAxisView::NegativeZ => palette::AXIS_GIZMO_Z,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_gizmo_projects_rotating_axes_and_only_endpoints_are_clickable() {
        let camera = Camera {
            target: Vec3::ZERO,
            distance: 100.0,
            yaw: 0.55,
            pitch: 0.45,
            ..Camera::default()
        };
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));
        let gizmo = axis_gizmo_markers(&camera, viewport, None);
        assert!(gizmo.is_some(), "camera basis should be valid");
        let Some((center, markers)) = gizmo else {
            panic!("required test setup or expected result was missing");
        };

        assert_eq!(markers.len(), 6);
        for marker in &markers {
            assert!(marker.projected_length > 0.0);
            assert_eq!(
                axis_gizmo_hit(&markers, center, marker.endpoint),
                Some(marker.axis)
            );
        }
        assert!(axis_gizmo_hit(&markers, center, center).is_none());
    }

    #[test]
    fn axis_gizmo_lives_bottom_right_and_lifts_above_section_panel() {
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1600.0, 900.0));
        let home = axis_gizmo_footprint_for(viewport, None);
        assert!(home.right() < viewport.right());
        assert!(home.bottom() < viewport.bottom());
        assert!(home.left() > viewport.center().x);
        assert!(home.top() > viewport.center().y);

        let panel = egui::Rect::from_min_size(egui::pos2(1240.0, 470.0), egui::vec2(352.0, 389.0));
        let lifted = axis_gizmo_footprint_for(viewport, Some(panel));
        assert!(!lifted.intersects(panel));
        assert!(lifted.bottom() <= panel.top());
    }

    #[test]
    fn axis_gizmo_palette_changes_with_the_viewport_background() {
        let light = axis_gizmo_palette(ViewportBackground::White);
        let dark = axis_gizmo_palette(ViewportBackground::Dark);

        assert_ne!(light.hub_fill, dark.hub_fill);
        assert_ne!(light.label, dark.label);
    }

    #[test]
    fn axis_gizmo_stays_inside_a_short_viewport_with_a_section_panel() {
        for size in [egui::vec2(800.0, 100.0), egui::vec2(80.0, 60.0)] {
            let viewport = egui::Rect::from_min_size(egui::pos2(400.0, 30.0), size);
            let panel = egui::Rect::from_min_size(viewport.min, egui::vec2(352.0, 389.0));
            let center = axis_gizmo_center(viewport, Some(panel));
            assert!(viewport.contains(center), "{center:?} outside {viewport:?}");
        }
    }

    #[test]
    fn non_finite_viewports_do_not_panic_placement() {
        let bad = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(f32::NAN, 400.0));
        let panel = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 400.0));
        let footprint = axis_gizmo_footprint_for(bad, Some(panel));
        assert!(footprint.center().is_finite());
        let bad_panel = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(f32::NAN, 400.0));
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let _ = axis_gizmo_footprint_for(viewport, Some(bad_panel));
    }
}
