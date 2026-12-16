//! 2D screen-space polygon and triangle intersection predicates.

use eframe::egui;

/// Minimum vertices required for a selection polygon.
const MIN_POLYGON_VERTICES: usize = 3;

/// 2D screen-space point in f64 for the intersection predicates.
#[derive(Clone, Copy)]
pub(super) struct ScreenPoint {
    x: f64,
    y: f64,
}

impl ScreenPoint {
    pub(super) fn new(point: egui::Pos2) -> Self {
        Self {
            x: f64::from(point.x),
            y: f64::from(point.y),
        }
    }
}

/// Twice the signed area of triangle (a, b, c); zero when collinear.
#[inline]
fn orient(a: ScreenPoint, b: ScreenPoint, c: ScreenPoint) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Whether the projected triangle intersects the closed outline; false for an empty outline.
pub(super) fn triangle_intersects_polygon(
    a: ScreenPoint,
    b: ScreenPoint,
    c: ScreenPoint,
    polygon: &[ScreenPoint],
) -> bool {
    if polygon.is_empty() {
        return false;
    }
    if polygon_contains(a, polygon) || polygon_contains(b, polygon) || polygon_contains(c, polygon)
    {
        return true;
    }
    for &point in polygon {
        if point_in_triangle(point, a, b, c) {
            return true;
        }
    }
    let triangle_edges = [(a, b), (b, c), (c, a)];
    let vertex_count = polygon.len();
    let mut previous = vertex_count - 1;
    for current in 0..vertex_count {
        let edge_start = polygon[previous];
        let edge_end = polygon[current];
        for &(t0, t1) in &triangle_edges {
            if segments_intersect(edge_start, edge_end, t0, t1) {
                return true;
            }
        }
        previous = current;
    }
    false
}

/// Whether `point` lies inside triangle (a, b, c), edges inclusive; false for a
/// degenerate triangle.
#[inline]
fn point_in_triangle(point: ScreenPoint, a: ScreenPoint, b: ScreenPoint, c: ScreenPoint) -> bool {
    if orient(a, b, c).abs() <= f64::EPSILON {
        return false;
    }
    let d1 = orient(a, b, point);
    let d2 = orient(b, c, point);
    let d3 = orient(c, a, point);
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_negative && has_positive)
}

/// Whether the closed segments intersect; a collinear touch counts only at exactly zero
/// orientation.
#[inline]
fn segments_intersect(p1: ScreenPoint, p2: ScreenPoint, p3: ScreenPoint, p4: ScreenPoint) -> bool {
    let d1 = orient(p3, p4, p1);
    let d2 = orient(p3, p4, p2);
    let d3 = orient(p1, p2, p3);
    let d4 = orient(p1, p2, p4);
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    (d1 == 0.0 && on_segment(p3, p4, p1))
        || (d2 == 0.0 && on_segment(p3, p4, p2))
        || (d3 == 0.0 && on_segment(p1, p2, p3))
        || (d4 == 0.0 && on_segment(p1, p2, p4))
}

/// Whether `point`, known to be collinear with segment (a, b), lies within it.
#[inline]
fn on_segment(a: ScreenPoint, b: ScreenPoint, point: ScreenPoint) -> bool {
    point.x >= a.x.min(b.x)
        && point.x <= a.x.max(b.x)
        && point.y >= a.y.min(b.y)
        && point.y <= a.y.max(b.y)
}

/// Whether `polygon` contains `point`; even-odd, orientation-agnostic.
#[inline]
fn polygon_contains(point: ScreenPoint, polygon: &[ScreenPoint]) -> bool {
    let vertex_count = polygon.len();
    if vertex_count < MIN_POLYGON_VERTICES {
        return false;
    }
    let mut inside = false;
    let mut previous_point = polygon[vertex_count - 1];
    let mut previous_above = previous_point.y > point.y;
    for &current_point in polygon {
        let current_above = current_point.y > point.y;
        if current_above != previous_above {
            let crossing_x = (previous_point.x - current_point.x) * (point.y - current_point.y)
                / (previous_point.y - current_point.y)
                + current_point.x;
            if point.x < crossing_x {
                inside = !inside;
            }
        }
        previous_point = current_point;
        previous_above = current_above;
    }
    inside
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::super::test_fixtures::box_polygon;
    use super::{ScreenPoint, polygon_contains, triangle_intersects_polygon};

    fn point_in_polygon(point: egui::Pos2, polygon: &[egui::Pos2]) -> bool {
        let polygon: Vec<ScreenPoint> = polygon.iter().copied().map(ScreenPoint::new).collect();
        polygon_contains(ScreenPoint::new(point), &polygon)
    }

    #[test]
    fn point_in_polygon_handles_box_and_concave_outlines() {
        let box_poly = box_polygon(egui::pos2(10.0, 10.0), egui::pos2(20.0, 30.0));
        assert!(point_in_polygon(egui::pos2(15.0, 20.0), &box_poly));
        assert!(!point_in_polygon(egui::pos2(5.0, 20.0), &box_poly));
        assert!(!point_in_polygon(egui::pos2(25.0, 20.0), &box_poly));
        assert!(!point_in_polygon(egui::pos2(15.0, 40.0), &box_poly));

        let concave = vec![
            egui::pos2(0.0, 0.0),
            egui::pos2(30.0, 0.0),
            egui::pos2(30.0, 10.0),
            egui::pos2(10.0, 10.0),
            egui::pos2(10.0, 30.0),
            egui::pos2(0.0, 30.0),
        ];
        assert!(point_in_polygon(egui::pos2(5.0, 20.0), &concave));
        assert!(point_in_polygon(egui::pos2(20.0, 5.0), &concave));
        assert!(!point_in_polygon(egui::pos2(20.0, 20.0), &concave));
    }

    #[test]
    fn an_empty_outline_intersects_no_triangle() {
        assert!(!triangle_intersects_polygon(
            ScreenPoint::new(egui::pos2(0.0, 0.0)),
            ScreenPoint::new(egui::pos2(10.0, 0.0)),
            ScreenPoint::new(egui::pos2(0.0, 10.0)),
            &[]
        ));
    }
}
