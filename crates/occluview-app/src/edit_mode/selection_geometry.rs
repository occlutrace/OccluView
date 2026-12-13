use eframe::egui;

/// 2D screen-space point in f64. The intersection predicates run in f64 so
/// large flat triangles and near-degenerate projections classify consistently
/// (f32 orientation determinants lose sign near-collinearly).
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

/// Twice the signed area of triangle (a, b, c): > 0 for one winding, < 0 for the
/// other, 0 when collinear. The single orientation predicate every 2D
/// intersection test below is built from.
#[inline]
fn orient(a: ScreenPoint, b: ScreenPoint, c: ScreenPoint) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Whether the projected triangle intersects the outline: any triangle vertex
/// inside, any outline vertex inside, or any edge pair crossing.
pub(super) fn triangle_intersects_polygon(
    a: ScreenPoint,
    b: ScreenPoint,
    c: ScreenPoint,
    polygon: &[ScreenPoint],
) -> bool {
    // Any triangle vertex inside the outline.
    if point_in_polygon_pts(a, polygon)
        || point_in_polygon_pts(b, polygon)
        || point_in_polygon_pts(c, polygon)
    {
        return true;
    }
    // Any outline vertex inside the triangle (the lasso inside one large triangle).
    for &point in polygon {
        if point_in_triangle(point, a, b, c) {
            return true;
        }
    }
    // Any outline edge crossing a triangle edge.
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

/// Whether `point` lies inside triangle (a, b, c), edges inclusive. A zero-area
/// projected triangle contains nothing.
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

/// Whether the closed segments (p1, p2) and (p3, p4) intersect, including
/// collinear touching. Classic four-orientation test, evaluated in f64.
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

/// Even-odd point-in-polygon on a closed outline in f64. Orientation-agnostic,
/// so it works in egui's y-down screen space. The straddle guard rules out the
/// horizontal-edge divide-by-zero, so no epsilon fudge is needed. The `above`
/// flag is carried across edges (one y-compare per vertex, not two per edge).
#[inline]
pub(super) fn point_in_polygon_pts(point: ScreenPoint, polygon: &[ScreenPoint]) -> bool {
    let vertex_count = polygon.len();
    if vertex_count < 3 {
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
