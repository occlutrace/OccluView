//! Planar predicates, triangle corner helpers, and quad projection for cap Delaunay repair.

use glam::{Vec2, Vec3};

/// The vertex of `triangle` that is neither `u` nor `v`; `None` when there is none.
pub(super) fn apex_of(triangle: [usize; 3], u: usize, v: usize) -> Option<usize> {
    triangle
        .into_iter()
        .find(|&vertex| vertex != u && vertex != v)
}

/// Replace the `edge.1` corner of `triangle` with `new_apex`; unchanged when that
/// corner is absent.
pub(super) fn replace_edge_apex(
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

/// Twice the signed area of `triangle` in the plane; the sign encodes winding.
pub(super) fn double_signed_area(uv: &[Vec2], triangle: [usize; 3]) -> f32 {
    let [a, b, c] = triangle.map(|index| uv[index]);
    (b - a).perp_dot(c - a)
}

/// Which side of the circumcircle of a triangle its fourth quad point lies on.
pub(super) enum CircleVerdict {
    Inside,
    Outside,
    Tie,
}

/// Which side of the circumcircle of `tri_a`, `tri_b`, `tri_c` the `query` point lies
/// on; the winding of the triangle does not change the verdict. The tie band is
/// relative to the mean squared distance from the query and the orientation test is
/// absolute, so the four points must be unit-sized as `normalized_quad` returns them.
/// A degenerate triangle returns `Outside`.
pub(super) fn circumcircle_verdict(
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

/// Project the quad `u -> apex1 -> v -> apex2` into its own tangent plane and
/// normalize it: `u` at the origin, the `u -> v` edge along +x, largest extent 1.
/// `None` when the `u -> v` edge or the Newell normal is degenerate, or the projected
/// extent is zero.
pub(super) fn quad_from_positions(
    positions: &[Vec3],
    u: usize,
    v: usize,
    apex1: usize,
    apex2: usize,
) -> Option<[Vec2; 4]> {
    let (pu, pv, pa1, pa2) = (
        positions[u],
        positions[v],
        positions[apex1],
        positions[apex2],
    );
    let e1 = pv - pu;
    if !e1.is_finite() || e1.length_squared() <= f32::EPSILON {
        return None;
    }
    let e1 = e1.normalize();
    let ring = [pu, pa1, pv, pa2];
    let mut normal = Vec3::ZERO;
    for i in 0..4 {
        let a = ring[i];
        let b = ring[(i + 1) % 4];
        normal.x += (a.y - b.y) * (a.z + b.z);
        normal.y += (a.z - b.z) * (a.x + b.x);
        normal.z += (a.x - b.x) * (a.y + b.y);
    }
    if !normal.is_finite() || normal.length_squared() <= f32::EPSILON {
        return None;
    }
    let e2 = normal.normalize().cross(e1);
    if !e2.is_finite() || e2.length_squared() <= f32::EPSILON {
        return None;
    }
    let project = |p: Vec3| {
        let d = p - pu;
        Vec2::new(d.dot(e1), d.dot(e2))
    };
    normalized_quad([project(pu), project(pv), project(pa1), project(pa2)])
}

/// Translate to the first corner and divide by the largest extent; `None` if degenerate.
pub(super) fn normalized_quad(points: [Vec2; 4]) -> Option<[Vec2; 4]> {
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
