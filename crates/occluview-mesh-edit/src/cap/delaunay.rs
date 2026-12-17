//! Delaunay predicates and quad parameterization for cap triangulations.

use glam::{DVec3, Vec2, Vec3};

use crate::model::numeric::narrow_f64_to_f32;

pub(crate) fn apex_of(triangle: [usize; 3], u: usize, v: usize) -> Option<usize> {
    triangle
        .into_iter()
        .find(|&vertex| vertex != u && vertex != v)
}

pub(crate) fn replace_edge_apex(
    triangle: [usize; 3],
    edge: (usize, usize),
    new_apex: usize,
) -> [usize; 3] {
    let mut result = triangle;
    for slot in &mut result {
        if *slot == edge.1 {
            *slot = new_apex;
            return result;
        }
    }
    result
}

/// Twice the signed `uv` area of `triangle`; positive counterclockwise.
pub(crate) fn double_signed_area(uv: &[Vec2], triangle: [usize; 3]) -> f32 {
    let [a, b, c] = triangle.map(|index| uv[index]);
    (b - a).perp_dot(c - a)
}

pub(crate) enum CircleVerdict {
    Inside,
    Outside,
    Tie,
}

/// Circumcircle verdict for `query` in unit-scale 2D; `Tie` in the relative band,
/// degenerate `Outside`.
pub(crate) fn circumcircle_verdict(
    tri_a: Vec2,
    tri_b: Vec2,
    tri_c: Vec2,
    query: Vec2,
) -> CircleVerdict {
    let orient = (tri_b - tri_a).perp_dot(tri_c - tri_a);
    if orient.abs() <= f32::EPSILON {
        return CircleVerdict::Outside;
    }
    let da = tri_a - query;
    let db = tri_b - query;
    let dc = tri_c - query;
    let det = da.length_squared() * db.perp_dot(dc) - db.length_squared() * da.perp_dot(dc)
        + dc.length_squared() * da.perp_dot(db);
    let reach = (da.length_squared() + db.length_squared() + dc.length_squared()) / 3.0;
    let tie_band = (reach * reach) * 1e-4;
    let signed = if orient > 0.0 { det } else { -det };
    if signed > tie_band {
        CircleVerdict::Inside
    } else if signed < -tie_band {
        CircleVerdict::Outside
    } else {
        CircleVerdict::Tie
    }
}

/// Project the quad ring onto its tangent plane as `[u, v, apex1, apex2]`; `None` if degenerate.
pub(crate) fn quad_from_positions(
    positions: &[Vec3],
    u: usize,
    v: usize,
    apex1: usize,
    apex2: usize,
) -> Option<[Vec2; 4]> {
    let raw = [
        positions[u],
        positions[v],
        positions[apex1],
        positions[apex2],
    ]
    .map(|point| DVec3::from_array(point.to_array().map(f64::from)));
    let origin = raw[0];
    let extent = raw
        .iter()
        .map(|point| (*point - origin).abs().max_element())
        .fold(0.0_f64, f64::max);
    if !extent.is_finite() || extent <= 0.0 {
        return None;
    }
    let points = raw.map(|point| (point - origin) / extent);
    let [pu, pv, pa1, pa2] = points;
    let delta = pv - pu;
    if !delta.is_finite() || delta.length_squared() <= f64::EPSILON {
        return None;
    }
    let e1 = delta.normalize();
    let ring = [pu, pa1, pv, pa2];
    let mut normal = DVec3::ZERO;
    for i in 0..4 {
        let a = ring[i];
        let b = ring[(i + 1) % 4];
        normal.x += (a.y - b.y) * (a.z + b.z);
        normal.y += (a.z - b.z) * (a.x + b.x);
        normal.z += (a.x - b.x) * (a.y + b.y);
    }
    if !normal.is_finite() || normal.length_squared() <= f64::EPSILON {
        return None;
    }
    let normal = normal.normalize();
    let e2 = normal.cross(e1);
    if !e2.is_finite() || e2.length_squared() <= f64::EPSILON {
        return None;
    }
    let e2 = e2.normalize();
    let project = |p: DVec3| {
        let d = p - pu;
        Vec2::new(narrow_f64_to_f32(d.dot(e1)), narrow_f64_to_f32(d.dot(e2)))
    };
    normalized_quad([project(pu), project(pv), project(pa1), project(pa2)])
}

/// Translate `points[0]` to the origin and divide by the largest extent; `None` if degenerate.
pub(crate) fn normalized_quad(points: [Vec2; 4]) -> Option<[Vec2; 4]> {
    let origin = points[0];
    let extent = points
        .iter()
        .map(|point| (*point - origin).abs().max_element())
        .fold(0.0_f32, f32::max);
    if !extent.is_finite() || extent <= 0.0 {
        return None;
    }
    let unit = points.map(|point| (point - origin) / extent);
    unit.iter().all(|point| point.is_finite()).then_some(unit)
}
