//! Shared leaf crate for geometry constants, vector and triangle math, and
//! nearest-surface queries over triangle soups.
//!
//! Values are in the caller's coordinate and length units; names with an `_mm`
//! suffix assume millimeters. Nothing here performs I/O, and the crate forbids
//! `unsafe`.
//!
//! [`surface::Soup`] is a borrowed mesh view. [`surface::SurfaceIndex`] builds an
//! exact nearest-triangle index in `f64` and answers queries in its build frame
//! with a source-id tie-break. [`surface::GeometryControl`] carries cancellation, a
//! wall-clock deadline, work ceilings and resident-byte admission.
//! [`surface::BuildOutcome`] and [`surface::QueryOutcome`] report stops.
//! [`TipStamp`] and its weight functions define the sculpt tip falloffs.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::expect_used, clippy::panic, clippy::unwrap_used))]

use glam::{DVec3, Vec2, Vec3};

mod tip_stamp;
pub use tip_stamp::{
    ball_weight, cylinder_weight, knife_weight, stamp_weight, TipStamp, CYLINDER_PLATEAU,
    KNIFE_AXIS_MIN_LENGTH, KNIFE_CROSS_RADIUS_SHARE,
};

/// Triangle-surface queries: mesh view, nearest-surface index, cancellation flag.
pub mod surface;

/// Above this many coincident vertices, normal agreement uses clustering.
pub const MAX_PAIRWISE_DUPLICATE_GROUP: usize = 256;

/// Cap on direction clusters for one coincident group; a group that needs more
/// leaves every slot in that group untouched.
pub const MAX_DUPLICATE_CLUSTERS: usize = 16;

/// Inclusive minimum dot product for a normal to join a group in the pairwise path,
/// or the running cluster direction in the clustered path.
pub const DUPLICATE_NORMAL_DOT: f32 = 0.5;

/// Average a coincident-position normal run into `out`, which must have at least
/// `member_count` slots; only those slots are written. A slot the average cannot
/// improve keeps its existing value, so a caller that prefills with `Vec3::ZERO`
/// keeps that member's source normal.
///
/// `source_normal` must return unit-length vectors or `Vec3::ZERO`. Above
/// [`MAX_PAIRWISE_DUPLICATE_GROUP`] members, a group that needs more than
/// [`MAX_DUPLICATE_CLUSTERS`] directions is left untouched.
pub fn average_duplicate_normal_group(
    member_count: usize,
    source_normal: impl Fn(usize) -> Vec3 + Copy,
    out: &mut [Vec3],
) {
    if member_count > MAX_PAIRWISE_DUPLICATE_GROUP {
        average_duplicate_normal_clusters(member_count, source_normal, out);
        return;
    }

    for (slot, output) in out.iter_mut().take(member_count).enumerate() {
        let current = source_normal(slot);
        if current.length_squared() <= f32::EPSILON {
            continue;
        }
        let mut normal = Vec3::ZERO;
        for neighbor in 0..member_count {
            let candidate = source_normal(neighbor);
            if candidate.length_squared() > f32::EPSILON
                && candidate.dot(current) >= DUPLICATE_NORMAL_DOT
            {
                normal += candidate;
            }
        }
        if normal.length_squared() > f32::EPSILON {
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
        if current.length_squared() <= f32::EPSILON {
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
        if mean.length_squared() > f32::EPSILON {
            if let Some(output) = out.get_mut(slot) {
                *output = mean;
            }
        }
    }
}

/// Squared facet-shape floor used by [`facet_contributes_normal`]: a finite facet
/// counts when `(2 * area / longest_edge^2)^2` exceeds this value.
pub const DEGENERATE_AREA_SIN: f32 = 1e-10;

/// Whether the face normal is long enough to count, given the squared longest
/// edge and squared normal length. For finite inputs this is
/// `(2 * area / longest_edge^2)^2 > DEGENERATE_AREA_SIN`.
#[inline]
#[must_use]
pub fn facet_contributes_normal(longest_edge_sq: f32, face_normal_length_sq: f32) -> bool {
    face_normal_length_sq > longest_edge_sq * longest_edge_sq * DEGENERATE_AREA_SIN
}

/// Closest parameter on segment `a -> b` to `point`, and squared distance.
/// `t` is clamped to `[0, 1]`; a segment whose squared length is at most
/// `f32::EPSILON` reports `t = 0` and the distance to `a`.
#[must_use]
pub fn closest_param_on_segment_2d(point: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let along = b - a;
    let length_sq = along.length_squared();
    let t = if length_sq <= f32::EPSILON {
        0.0
    } else {
        ((point - a).dot(along) / length_sq).clamp(0.0, 1.0)
    };
    (t, point.distance_squared(a + along * t))
}

/// Lattice step for deciding two positions are the same point. Keys round to the
/// nearest step, so points closer than the step can land in different cells; a
/// non-finite lane maps to 0.
pub const COINCIDENT_POSITION_EPS_MM: f32 = 0.002;

/// Quantize a position in millimeters onto the [`COINCIDENT_POSITION_EPS_MM`]
/// lattice; a non-finite lane maps to 0.
#[must_use]
pub fn coincident_position_key(position: [f32; 3]) -> [i32; 3] {
    [
        position_lane_key(position[0]),
        position_lane_key(position[1]),
        position_lane_key(position[2]),
    ]
}

#[allow(clippy::cast_possible_truncation)]
fn position_lane_key(value: f32) -> i32 {
    if !value.is_finite() {
        return 0;
    }

    let scaled = f64::from(value / COINCIDENT_POSITION_EPS_MM).round();
    if scaled <= f64::from(i32::MIN) {
        i32::MIN
    } else if scaled >= f64::from(i32::MAX) {
        i32::MAX
    } else {
        scaled as i32
    }
}

/// Summed area-weighted face normals. Each triangle adds `(b - a) x (c - a)` to
/// its three corners, so the result is not normalized; callers that need unit
/// normals normalize the nonzero entries.
///
/// Triangles with an out-of-range index or a missing position from `position`
/// are skipped, as is a trailing partial index triple. Degenerate facets add
/// nothing, so a vertex with no contributing facet stays `Vec3::ZERO`. The
/// result has `vertex_count` entries.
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
        let face_normal = (b - a).cross(c - a);
        let longest_edge_sq = (b - a)
            .length_squared()
            .max((c - b).length_squared())
            .max((a - c).length_squared());
        if face_normal.is_finite()
            && facet_contributes_normal(longest_edge_sq, face_normal.length_squared())
        {
            normals[ia] += face_normal;
            normals[ib] += face_normal;
            normals[ic] += face_normal;
        }
    }
    normals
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

/// Closest point on triangle `a b c` and the feature that holds it.
///
/// Inputs and output share one frame. The region tests assume a nonzero-area
/// triangle; a finite degenerate triangle falls back to a corner or edge point
/// that is not necessarily the closest point of its hull. No branch divides by
/// zero.
#[must_use]
pub fn closest_feature_on_triangle(
    point: DVec3,
    a: DVec3,
    b: DVec3,
    c: DVec3,
) -> (DVec3, ClosestTriangleFeature) {
    use ClosestTriangleFeature::{Corner, Edge, Face};

    let ab = b - a;
    let ac = c - a;
    let ap = point - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, Corner(0));
    }
    let bp = point - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    let vc = d1 * d4 - d3 * d2;
    if d3 >= 0.0 && d4 <= d3 {
        return (b, Corner(1));
    }
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let denominator = d1 - d3;
        if denominator > 0.0 {
            return (a + ab * (d1 / denominator), Edge(0));
        }
        return (a, Corner(0));
    }
    let cp = point - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, Corner(2));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let denominator = d2 - d6;
        if denominator > 0.0 {
            return (a + ac * (d2 / denominator), Edge(2));
        }
        return (a, Corner(0));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let denominator = (d4 - d3) + (d5 - d6);
        if denominator > 0.0 {
            return (b + (c - b) * ((d4 - d3) / denominator), Edge(1));
        }
        return (b, Corner(1));
    }
    let total = va + vb + vc;
    if total <= 0.0 {
        return (a, Corner(0));
    }
    (a + ab * (vb / total) + ac * (vc / total), Face)
}

/// Closest point on triangle `a b c`; see [`closest_feature_on_triangle`] for
/// degenerate input.
#[must_use]
pub fn closest_point_on_triangle(point: DVec3, a: DVec3, b: DVec3, c: DVec3) -> DVec3 {
    closest_feature_on_triangle(point, a, b, c).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coincident_positions_share_a_cell_and_non_finite_maps_to_origin() {
        let origin = [0.0_f32, 0.0, 0.0];
        let inside = [COINCIDENT_POSITION_EPS_MM * 0.4, 0.0, 0.0];
        let outside = [COINCIDENT_POSITION_EPS_MM * 4.0, 0.0, 0.0];

        assert_eq!(
            coincident_position_key(origin),
            coincident_position_key(inside),
            "positions inside the tolerance must be one point"
        );
        assert_ne!(
            coincident_position_key(origin),
            coincident_position_key(outside),
            "positions well outside it must not be"
        );
        assert_eq!(
            coincident_position_key([f32::NAN, f32::INFINITY, 0.0]),
            [0, 0, 0]
        );
    }

    #[test]
    fn degenerate_gate_matches_the_accumulator() {
        let right: [f32; 3] = [0.0, 0.0, 0.0];
        let sliver: [f32; 3] = [1e-6, 0.0, 0.0];
        let third: [f32; 3] = [0.0, 1.0, 0.0];
        let positions = [right, sliver, third];
        let normals =
            accumulate_smooth_normals(3, &[0, 1, 2], |i| Some(Vec3::from_array(positions[i])));
        assert_eq!(
            normals[0],
            Vec3::ZERO,
            "a facet below the gate must not contribute a normal"
        );
        assert!(
            facet_contributes_normal(2.0, 1.0),
            "a healthy facet must contribute"
        );
        assert!(
            !facet_contributes_normal(2.0, 1e-12),
            "a sliver far below the gate must not contribute"
        );
    }

    #[test]
    fn duplicate_normal_group_past_the_pairwise_limit_averages_each_crease_side() {
        let count = MAX_PAIRWISE_DUPLICATE_GROUP + 3;
        let mut out = vec![Vec3::ZERO; count];
        average_duplicate_normal_group(
            count,
            |slot| if slot % 2 == 0 { Vec3::X } else { Vec3::Y },
            &mut out,
        );
        for (slot, normal) in out.iter().enumerate() {
            let expected = if slot % 2 == 0 { Vec3::X } else { Vec3::Y };
            assert!(normal.dot(expected) > 0.99, "slot {slot} got {normal:?}");
        }
    }

    #[test]
    fn duplicate_normal_group_leaves_a_zero_source_slot_unchanged() {
        let mut out = [Vec3::Z; 2];
        average_duplicate_normal_group(
            2,
            |slot| if slot == 0 { Vec3::ZERO } else { Vec3::X },
            &mut out,
        );
        assert_eq!(out[0], Vec3::Z);
        assert!(out[1].dot(Vec3::X) > 0.99);
    }

    #[test]
    fn closest_segment_parameter_clamps_and_handles_degenerate_segments() {
        let (middle_t, middle_distance_sq) = closest_param_on_segment_2d(
            Vec2::new(3.0, 4.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
        );
        assert!((middle_t - 0.3).abs() < f32::EPSILON);
        assert!((middle_distance_sq - 16.0).abs() < f32::EPSILON);

        let (end_t, end_distance_sq) =
            closest_param_on_segment_2d(Vec2::new(-2.0, 0.0), Vec2::ZERO, Vec2::X);
        assert!(end_t.abs() < f32::EPSILON);
        assert!((end_distance_sq - 4.0).abs() < f32::EPSILON);

        let (point_t, point_distance_sq) = closest_param_on_segment_2d(
            Vec2::new(4.0, 6.0),
            Vec2::new(1.0, 2.0),
            Vec2::new(1.0, 2.0),
        );
        assert!(point_t.abs() < f32::EPSILON);
        assert!((point_distance_sq - 25.0).abs() < f32::EPSILON);
    }

    #[test]
    fn out_of_range_triangle_is_skipped() {
        let normals = accumulate_smooth_normals(3, &[0, 1, 9], |i| match i {
            0 => Some(Vec3::X),
            1 => Some(Vec3::Y),
            _ => None,
        });
        assert_eq!(normals, vec![Vec3::ZERO; 3]);
    }

    #[test]
    fn out_of_range_triangle_is_skipped_when_lookup_has_extra_positions() {
        let positions = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let normals = accumulate_smooth_normals(2, &[0, 1, 2], |i| positions.get(i).copied());
        assert_eq!(normals, vec![Vec3::ZERO; 2]);
    }

    #[test]
    fn missing_position_skips_the_facet() {
        let positions = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let normals = accumulate_smooth_normals(4, &[0, 1, 3], |i| positions.get(i).copied());
        assert_eq!(normals, vec![Vec3::ZERO; 4]);
    }

    #[test]
    fn closest_triangle_feature_is_independent_of_triangle_scale() {
        for scale in [1e-8, 1e-4, 1.0, 1e8] {
            let a = DVec3::ZERO;
            let b = DVec3::X * scale;
            let c = DVec3::Y * scale;
            for (query, expected, feature) in [
                (
                    DVec3::new(0.25, 0.25, 1.0),
                    DVec3::new(0.25, 0.25, 0.0),
                    ClosestTriangleFeature::Face,
                ),
                (
                    DVec3::new(0.5, -1.0, 0.0),
                    DVec3::new(0.5, 0.0, 0.0),
                    ClosestTriangleFeature::Edge(0),
                ),
            ] {
                let (closest, actual_feature) = closest_feature_on_triangle(query * scale, a, b, c);
                assert_eq!(actual_feature, feature, "scale={scale}, query={query}");
                assert!((closest / scale - expected).length() < 1e-12);
            }
        }
    }
}
