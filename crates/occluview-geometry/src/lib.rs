//! Shared leaf crate for geometry constants, vector and triangle math, sculpt tip
//! falloffs and nearest-surface queries over triangle soups.
//!
//! Values are in the caller's coordinate and length units; `_mm` names assume
//! millimeters. No I/O; no `unsafe`.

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

/// Closest point on triangle `a b c` and the feature that holds it. Inputs and output
/// share one frame. A degenerate triangle falls back to a corner or edge point that is
/// not necessarily closest; no branch divides by zero.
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

/// Closest point on triangle `a b c`; see [`closest_feature_on_triangle`] for degenerate input.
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
    fn duplicate_normal_group_ignores_non_finite_sources_and_sums() {
        let mut pairwise = [Vec3::Y; 3];
        average_duplicate_normal_group(
            3,
            |slot| match slot {
                0 => Vec3::new(f32::NAN, 0.0, 0.0),
                1 => Vec3::X,
                _ => Vec3::new(f32::INFINITY, 0.0, 0.0),
            },
            &mut pairwise,
        );
        assert_eq!(pairwise, [Vec3::Y, Vec3::X, Vec3::Y]);

        let mut overflow = [Vec3::Y; 2];
        average_duplicate_normal_group(2, |_| Vec3::splat(3e38), &mut overflow);
        assert_eq!(overflow, [Vec3::Y; 2]);

        let count = MAX_PAIRWISE_DUPLICATE_GROUP + 1;
        let mut clustered = vec![Vec3::Y; count];
        average_duplicate_normal_group(
            count,
            |slot| match slot {
                0 => Vec3::new(f32::NAN, 0.0, 0.0),
                1 => Vec3::new(f32::INFINITY, 0.0, 0.0),
                _ => Vec3::X,
            },
            &mut clustered,
        );
        assert_eq!(clustered[0], Vec3::Y);
        assert_eq!(clustered[1], Vec3::Y);
        assert!(clustered[2..].iter().all(|normal| *normal == Vec3::X));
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
    fn trailing_partial_index_triple_is_ignored() {
        let positions = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let normals = accumulate_smooth_normals(3, &[0, 1, 2, 0, 1], |i| positions.get(i).copied());
        assert_eq!(normals, vec![Vec3::Z; 3]);
    }

    #[test]
    fn non_finite_facet_positions_are_skipped_without_a_normal() {
        let positions = [Vec3::ZERO, Vec3::X, Vec3::new(f32::NAN, 1.0, 0.0)];
        let normals = accumulate_smooth_normals(3, &[0, 1, 2], |i| positions.get(i).copied());
        assert_eq!(normals, vec![Vec3::ZERO; 3]);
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

    #[test]
    fn closest_triangle_feature_reports_each_corner_edge_and_face() {
        let a = DVec3::ZERO;
        let b = DVec3::new(2.0, 0.0, 0.0);
        let c = DVec3::new(0.0, 2.0, 0.0);
        for (query, expected, feature) in [
            (
                DVec3::new(0.5, 0.5, 1.0),
                DVec3::new(0.5, 0.5, 0.0),
                ClosestTriangleFeature::Face,
            ),
            (
                DVec3::new(1.0, -1.0, 0.0),
                DVec3::new(1.0, 0.0, 0.0),
                ClosestTriangleFeature::Edge(0),
            ),
            (
                DVec3::new(2.0, 2.0, 0.0),
                DVec3::new(1.0, 1.0, 0.0),
                ClosestTriangleFeature::Edge(1),
            ),
            (
                DVec3::new(-1.0, 0.5, 0.0),
                DVec3::new(0.0, 0.5, 0.0),
                ClosestTriangleFeature::Edge(2),
            ),
            (
                DVec3::new(-1.0, -1.0, 1.0),
                DVec3::ZERO,
                ClosestTriangleFeature::Corner(0),
            ),
            (
                DVec3::new(3.0, -1.0, 1.0),
                b,
                ClosestTriangleFeature::Corner(1),
            ),
            (
                DVec3::new(-1.0, 3.0, 1.0),
                c,
                ClosestTriangleFeature::Corner(2),
            ),
        ] {
            let (closest, actual_feature) = closest_feature_on_triangle(query, a, b, c);
            assert_eq!(actual_feature, feature, "query {query:?}");
            assert!(
                (closest - expected).length() < 1e-12,
                "query {query:?} got {closest:?}"
            );
        }
    }

    #[test]
    fn degenerate_triangle_falls_back_to_a_finite_corner_or_edge_point() {
        let a = DVec3::ZERO;
        let b = DVec3::new(1.0, 0.0, 0.0);
        let c = DVec3::new(2.0, 0.0, 0.0);
        let (closest, feature) = closest_feature_on_triangle(DVec3::new(0.0, 5.0, 0.0), a, b, c);
        assert!(closest.is_finite());
        assert!(matches!(
            feature,
            ClosestTriangleFeature::Corner(_) | ClosestTriangleFeature::Edge(_)
        ));
    }

    #[test]
    fn facet_gate_rejects_the_exact_floor_and_accepts_the_next_value() {
        let floor = 2.0_f32 * 2.0 * DEGENERATE_AREA_SIN;
        assert!(!facet_contributes_normal(2.0, floor));
        assert!(facet_contributes_normal(
            2.0,
            f32::from_bits(floor.to_bits() + 1)
        ));
    }

    #[test]
    fn facet_gate_does_not_overflow_on_large_edges() {
        assert!(facet_contributes_normal(1.0e20, 1.0e35));
    }

    #[test]
    fn coincident_position_key_clamps_large_finite_coordinates() {
        assert_eq!(
            coincident_position_key([f32::MAX, f32::MIN, f32::MAX]),
            [i32::MAX, i32::MIN, i32::MAX]
        );
    }

    #[test]
    fn closest_segment_parameter_survives_large_finite_coordinates() {
        let (t, distance_sq) =
            closest_param_on_segment_2d(Vec2::new(5.0e19, 0.0), Vec2::ZERO, Vec2::new(1.0e20, 0.0));
        assert!((t - 0.5).abs() < 1.0e-6, "t = {t}");
        assert!(distance_sq.is_finite(), "distance squared = {distance_sq}");
    }

    #[test]
    fn closest_segment_parameter_survives_endpoints_beyond_f32_difference_range() {
        let (t, distance_sq) = closest_param_on_segment_2d(
            Vec2::ZERO,
            Vec2::new(-f32::MAX, 0.0),
            Vec2::new(f32::MAX, 0.0),
        );
        assert!((t - 0.5).abs() <= f32::EPSILON, "t = {t}");
        assert_eq!(distance_sq, 0.0);
    }
}
