//! Shared leaf crate for geometry constants, vector and triangle math, and surface queries.
#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        clippy::panic,
        clippy::unwrap_used,
        clippy::float_cmp,
        reason = "unit tests may unwrap, panic and compare exact values"
    )
)]

use glam::{DVec3, Vec2, Vec3};

mod tip_stamp;

pub use tip_stamp::{
    CYLINDER_PLATEAU, KNIFE_AXIS_MIN_LENGTH, KNIFE_CROSS_RADIUS_SHARE, TipStamp, ball_weight,
    cylinder_weight, knife_weight, stamp_weight,
};

pub mod surface;

/// Above this many coincident vertices, normal agreement uses clustering.
pub const MAX_PAIRWISE_DUPLICATE_GROUP: usize = 256;

/// Cluster cap for a clustered run; a run needing more clusters stays untouched.
pub const MAX_DUPLICATE_CLUSTERS: usize = 16;

/// Inclusive dot-product floor for joining a normal group.
pub const DUPLICATE_NORMAL_DOT: f32 = 0.5;

/// Average one coincident-position normal run into the first `member_count` slots of `out`;
/// `source_normal` yields unit vectors or `Vec3::ZERO`. Unusable sources, cancelling sums and
/// missing output slots stay untouched. Runs above [`MAX_PAIRWISE_DUPLICATE_GROUP`] cluster;
/// a clustered run that would exceed [`MAX_DUPLICATE_CLUSTERS`] clusters stays untouched.
pub fn average_duplicate_normal_group(
    member_count: usize,
    source_normal: impl Fn(usize) -> Vec3 + Copy,
    out: &mut [Vec3],
) {
    fn usable(normal: Vec3) -> bool {
        normal.is_finite() && normal.length_squared() > f32::EPSILON
    }

    if member_count > MAX_PAIRWISE_DUPLICATE_GROUP {
        average_duplicate_normal_clusters(member_count, source_normal, out);
        return;
    }

    for (slot, output) in out.iter_mut().take(member_count).enumerate() {
        let current = source_normal(slot);
        if !usable(current) {
            continue;
        }
        let mut normal = Vec3::ZERO;
        for neighbor in 0..member_count {
            let candidate = source_normal(neighbor);
            if usable(candidate) && candidate.dot(current) >= DUPLICATE_NORMAL_DOT {
                normal += candidate;
            }
        }
        if usable(normal) {
            *output = normal.normalize();
        }
    }
}

fn average_duplicate_normal_clusters(
    member_count: usize,
    source_normal: impl Fn(usize) -> Vec3 + Copy,
    out: &mut [Vec3],
) {
    let mut sums: Vec<Vec3> = Vec::new();
    let mut assigned: Vec<Option<usize>> = vec![None; member_count];

    for (slot, assignment) in assigned.iter_mut().enumerate() {
        let current = source_normal(slot);
        if !current.is_finite() || current.length_squared() <= f32::EPSILON {
            continue;
        }
        let existing = sums
            .iter()
            .position(|sum| sum.normalize_or_zero().dot(current) >= DUPLICATE_NORMAL_DOT);
        if let Some(cluster) = existing {
            sums[cluster] += current;
            *assignment = Some(cluster);
        } else {
            if sums.len() == MAX_DUPLICATE_CLUSTERS {
                return;
            }
            sums.push(current);
            *assignment = Some(sums.len() - 1);
        }
    }

    for (slot, cluster) in assigned.iter().enumerate() {
        let Some(cluster) = *cluster else { continue };
        let mean = sums[cluster].normalize_or_zero();
        if mean.is_finite()
            && mean.length_squared() > f32::EPSILON
            && let Some(output) = out.get_mut(slot)
        {
            *output = mean;
        }
    }
}

/// Squared facet-shape floor used by [`facet_contributes_normal`].
pub const DEGENERATE_AREA_SIN: f32 = 1e-10;

/// Whether `face_normal_length_sq > longest_edge_sq * longest_edge_sq * DEGENERATE_AREA_SIN`.
#[inline]
#[must_use]
pub fn facet_contributes_normal(longest_edge_sq: f32, face_normal_length_sq: f32) -> bool {
    let threshold = longest_edge_sq * longest_edge_sq * DEGENERATE_AREA_SIN;
    if threshold.is_finite() {
        face_normal_length_sq > threshold
    } else {
        f64::from(face_normal_length_sq)
            > f64::from(longest_edge_sq)
                * f64::from(longest_edge_sq)
                * f64::from(DEGENERATE_AREA_SIN)
    }
}

/// Closest parameter on segment `a -> b` to `point`, and squared distance. `t` is
/// clamped to `[0, 1]`; squared length at most `f32::EPSILON` reports `t = 0` and distance to `a`.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    reason = "the overflow fallback narrows a clamped parameter and squared distance to f32"
)]
pub fn closest_param_on_segment_2d(point: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let along = b - a;
    let length_sq = along.length_squared();
    let offset = point - a;
    let dot = offset.dot(along);
    if length_sq.is_finite() && dot.is_finite() {
        let t = if length_sq <= f32::EPSILON {
            0.0
        } else {
            (dot / length_sq).clamp(0.0, 1.0)
        };
        (t, point.distance_squared(a + along * t))
    } else {
        let along = b.as_dvec2() - a.as_dvec2();
        let offset = point.as_dvec2() - a.as_dvec2();
        let length_sq = along.length_squared();
        let t = if length_sq <= f64::from(f32::EPSILON) {
            0.0
        } else {
            (offset.dot(along) / length_sq).clamp(0.0, 1.0)
        };
        (t as f32, (offset - along * t).length_squared() as f32)
    }
}

/// Quantization step, in millimeters; points closer than one step can cross a cell boundary.
pub const COINCIDENT_POSITION_EPS_MM: f32 = 0.002;

/// Quantize onto `COINCIDENT_POSITION_EPS_MM` cells; non-finite maps to 0, finite clamps to `i32`.
#[must_use]
pub fn coincident_position_key(position: [f32; 3]) -> [i32; 3] {
    [
        position_lane_key(position[0]),
        position_lane_key(position[1]),
        position_lane_key(position[2]),
    ]
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "the scaled value is clamped to the i32 range before the cast"
)]
fn position_lane_key(value: f32) -> i32 {
    if !value.is_finite() {
        return 0;
    }

    let scaled = (f64::from(value) / f64::from(COINCIDENT_POSITION_EPS_MM)).round();
    if scaled <= f64::from(i32::MIN) {
        i32::MIN
    } else if scaled >= f64::from(i32::MAX) {
        i32::MAX
    } else {
        scaled as i32
    }
}

/// Area-weighted normal of one triangle, `None` when it has no usable plane.
#[must_use]
pub fn facet_normal(a: Vec3, b: Vec3, c: Vec3) -> Option<Vec3> {
    let face_normal = (b - a).cross(c - a);
    let longest_edge_sq = (b - a)
        .length_squared()
        .max((c - b).length_squared())
        .max((a - c).length_squared());
    (face_normal.is_finite()
        && facet_contributes_normal(longest_edge_sq, face_normal.length_squared()))
    .then_some(face_normal)
}

/// Summed area-weighted face normals, not normalized. Triangles with an out-of-range
/// index, missing position, non-finite normal or face below [`facet_contributes_normal`]
/// are skipped, as is a trailing partial index triple; untouched vertices stay `Vec3::ZERO`.
#[must_use]
pub fn accumulate_smooth_normals(
    vertex_count: usize,
    indices: &[u32],
    position: impl Fn(usize) -> Option<Vec3>,
) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; vertex_count];
    for triangle in indices.as_chunks::<3>().0 {
        let ia = triangle[0] as usize;
        let ib = triangle[1] as usize;
        let ic = triangle[2] as usize;
        if ia >= vertex_count || ib >= vertex_count || ic >= vertex_count {
            continue;
        }
        let (Some(a), Some(b), Some(c)) = (position(ia), position(ib), position(ic)) else {
            continue;
        };
        if let Some(face_normal) = facet_normal(a, b, c) {
            normals[ia] += face_normal;
            normals[ib] += face_normal;
            normals[ic] += face_normal;
        }
    }
    normals
}

/// Squared sine of the largest corner angle at or below which a triangle has no usable plane.
/// Such a triangle is flat to within a millionth of its longest edge, finer than `f32` scan
/// coordinates resolve.
const MIN_PLANE_SIN_SQ: f64 = 1e-12;

/// Power of two at or below `magnitude`, the smallest normal for subnormal input, and `1.0`
/// for zero or non-finite input.
fn binary_scale(magnitude: f64) -> f64 {
    if !magnitude.is_finite() || magnitude <= 0.0 {
        return 1.0;
    }
    let exponent = ((magnitude.to_bits() >> 52) & 0x7ff).max(1);
    f64::from_bits(exponent << 52)
}

/// Barycentric weights of the projection of `point` onto the plane of triangle `(a, b, c)`,
/// all in one frame. Returns `None` for non-finite input or a triangle without a usable plane:
/// the squared sine of its largest corner angle is at most `1e-12`. The verdict does not
/// depend on the order of the corners.
#[must_use]
pub fn triangle_barycentric_weights(point: DVec3, triangle: [DVec3; 3]) -> Option<[f64; 3]> {
    if !point.is_finite() || triangle.iter().any(|corner| !corner.is_finite()) {
        return None;
    }
    let [a, b, c] = triangle;
    // Scaling by a power of two keeps the threshold and cross product in range without rounding.
    let scale = binary_scale((b - a).abs().max_element().max((c - a).abs().max_element()));
    // Work from the corner opposite the longest edge: it has the largest angle, so its two edges
    // carry the least rounding and the same sine comes out for every vertex order.
    let opposite = [
        ((c - b) / scale).length_squared(),
        ((a - c) / scale).length_squared(),
        ((b - a) / scale).length_squared(),
    ];
    let anchor = if opposite[0] >= opposite[1] && opposite[0] >= opposite[2] {
        0
    } else if opposite[1] >= opposite[2] {
        1
    } else {
        2
    };
    let (next, last) = ((anchor + 1) % 3, (anchor + 2) % 3);
    let v0 = (triangle[next] - triangle[anchor]) / scale;
    let v1 = (triangle[last] - triangle[anchor]) / scale;
    // The rounding error of a cross product grows with one over the sine of the angle; the Gram
    // determinant `d00 * d11 - d01 * d01` loses digits with the sine squared.
    let normal = v0.cross(v1);
    let area_sq = normal.length_squared();
    if !area_sq.is_finite()
        || area_sq <= MIN_PLANE_SIN_SQ * v0.length_squared() * v1.length_squared()
    {
        return None;
    }
    // The offset is dotted before it is scaled: a probe far along the plane normal would
    // overflow as a scaled vector although its part in the plane is small.
    let offset = point - triangle[anchor];
    let mut weights = [0.0; 3];
    weights[next] = offset.dot(v1.cross(normal)) / area_sq / scale;
    weights[last] = offset.dot(normal.cross(v0)) / area_sq / scale;
    weights[anchor] = 1.0 - weights[next] - weights[last];
    weights
        .iter()
        .all(|weight| weight.is_finite())
        .then_some(weights)
}

/// Which part of a triangle contains its closest point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClosestTriangleFeature {
    /// Interior of the triangle.
    Face,
    /// Edge `0` is `a`-`b`, `1` is `b`-`c`, `2` is `c`-`a`.
    Edge(u8),
    /// Corner `0` is `a`, `1` is `b`, `2` is `c`.
    Corner(u8),
}

/// Closest point on triangle `a b c` and the feature that holds it. Inputs and output
/// share one frame. A triangle without a usable plane yields a corner or edge point that
/// is not necessarily closest; no branch divides by zero.
#[must_use]
pub fn closest_feature_on_triangle(
    point: DVec3,
    a: DVec3,
    b: DVec3,
    c: DVec3,
) -> (DVec3, ClosestTriangleFeature) {
    use ClosestTriangleFeature::{Corner, Edge, Face};

    // Power-of-two scaling keeps the region products in range without changing any ratio.
    let to_b = b - a;
    let to_c = c - a;
    let scale = binary_scale(to_b.abs().max_element().max(to_c.abs().max_element()));
    let ab = to_b / scale;
    let ac = to_c / scale;
    let ap = (point - a) / scale;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, Corner(0));
    }
    // Every later dot and cross product starts from `ap`: subtracting a corner from a far
    // point rounds the triangle away, subtracting two products of its edges does not.
    let bc = (c - b) / scale;
    let normal = ab.cross(ac);
    let d3 = d1 - ab.length_squared();
    let past_b = bc.dot(ap) - bc.dot(ab);
    let vc = normal.dot(ab.cross(ap));
    if d3 >= 0.0 && past_b <= 0.0 {
        return (b, Corner(1));
    }
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let denominator = d1 - d3;
        if denominator > 0.0 {
            return (a + to_b * (d1 / denominator), Edge(0));
        }
        return (a, Corner(0));
    }
    let d6 = d2 - ac.length_squared();
    let past_c = bc.dot(ac) - bc.dot(ap);
    if d6 >= 0.0 && past_c <= 0.0 {
        return (c, Corner(2));
    }
    let vb = normal.dot(ap.cross(ac));
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let denominator = d2 - d6;
        if denominator > 0.0 {
            return (a + to_c * (d2 / denominator), Edge(2));
        }
        return (a, Corner(0));
    }
    let va = normal.dot(bc.cross(ap) - bc.cross(ab));
    if va <= 0.0 && past_b >= 0.0 && past_c >= 0.0 {
        let denominator = past_b + past_c;
        if denominator > 0.0 {
            return (b + (c - b) * (past_b / denominator), Edge(1));
        }
        return (b, Corner(1));
    }
    // `va`, `vb` and `vc` only pick the region: on a thin triangle they are too coarse to place
    // the point. With the projection outside the triangle the closest edge point is the answer;
    // without a usable plane it is off by less than the width of the triangle.
    match triangle_barycentric_weights(point, [a, b, c]) {
        Some(weights) if weights.iter().all(|weight| *weight >= 0.0) => {
            (a + to_b * weights[1] + to_c * weights[2], Face)
        }
        _ => closest_feature_on_edges(point, [a, b, c]),
    }
}

/// Closest point on the three edges of a triangle; an edge whose squared length is zero or
/// not finite counts as its start corner.
fn closest_feature_on_edges(point: DVec3, corners: [DVec3; 3]) -> (DVec3, ClosestTriangleFeature) {
    use ClosestTriangleFeature::{Corner, Edge};

    let mut best = (corners[0], Corner(0));
    let mut best_sq = point.distance_squared(corners[0]);
    for (edge, next) in [(0u8, 1u8), (1, 2), (2, 0)] {
        let start = corners[usize::from(edge)];
        let end = corners[usize::from(next)];
        let along = end - start;
        let length_sq = along.length_squared();
        let t = if length_sq > 0.0 && length_sq.is_finite() {
            ((point - start).dot(along) / length_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (candidate, feature) = if t <= 0.0 {
            (start, Corner(edge))
        } else if t >= 1.0 {
            (end, Corner(next))
        } else {
            (start + along * t, Edge(edge))
        };
        let distance_sq = point.distance_squared(candidate);
        if distance_sq < best_sq {
            best = (candidate, feature);
            best_sq = distance_sq;
        }
    }
    best
}

/// Closest point on triangle `a b c`; see [`closest_feature_on_triangle`] for degenerate input.
#[must_use]
pub fn closest_point_on_triangle(point: DVec3, a: DVec3, b: DVec3, c: DVec3) -> DVec3 {
    closest_feature_on_triangle(point, a, b, c).0
}

#[cfg(test)]
mod tests;
