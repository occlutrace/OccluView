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

#[test]
fn degenerate_triangle_never_takes_the_face_branch() {
    // c = -6b exactly: a, b, c are collinear and the triangle has zero area.
    let a = DVec3::ZERO;
    let b = DVec3::new(-1.0, -2.5, -1.0);
    let c = DVec3::new(6.0, 15.0, 6.0);
    let query = DVec3::new(
        -1.410_689_178_066_670_4,
        -1.353_097_616_125_197,
        -3.382_584_060_240_305_7,
    );
    let (closest, feature) = closest_feature_on_triangle(query, a, b, c);
    assert!(
        matches!(
            feature,
            ClosestTriangleFeature::Corner(_) | ClosestTriangleFeature::Edge(_)
        ),
        "a degenerate triangle must fall back to a corner or edge, got {feature:?} at {closest:?}"
    );
    // The foot on the line through b lies at t = 0.99103 of a-b, 2.6758352 mm away.
    assert!((query.distance(closest) - 2.675_835_203_368).abs() < 1e-9);

    let huge_a = DVec3::ZERO;
    let huge_b = DVec3::new(1.0e200, 0.0, 0.0);
    let huge_c = DVec3::new(2.0e200, 0.0, 0.0);
    let query = DVec3::new(0.5e200, 1.0e150, 0.0);
    let (closest, feature) = closest_feature_on_triangle(query, huge_a, huge_b, huge_c);
    assert!(
        closest.is_finite(),
        "degenerate fallback must be a point, got {closest:?} ({feature:?})"
    );
}

/// Corners of one listing and the probe point's weights in that order.
type WeighedTriangle = ([DVec3; 3], [f64; 3]);

/// A thin triangle `(0, b, c)` in a tilted plane whose corners and probe point are exact in
/// `f64` while their dot products round, listed from each corner in turn with the probe
/// point's weights in that order.
fn thin_triangles(width: f64) -> (DVec3, [WeighedTriangle; 3]) {
    let stretch = 1.0 + (-13.0_f64).exp2() + (-31.0_f64).exp2();
    let along = DVec3::new(2.0, 3.0, 6.0) * stretch;
    let across = DVec3::new(3.0, -6.0, 2.0) * width;
    let (a, b, c) = (DVec3::ZERO, along, along * 0.8125 + across);
    // 0.25 a + 0.25 b + 0.5 c
    let probe = along * 0.65625 + across * 0.5;
    (
        probe,
        [
            ([a, b, c], [0.25, 0.25, 0.5]),
            ([b, c, a], [0.25, 0.5, 0.25]),
            ([c, a, b], [0.5, 0.25, 0.25]),
        ],
    )
}

#[test]
fn thin_triangle_weights_match_the_exact_values() {
    // Corner sines from 2.5e-5 down to 1.2e-6.
    for width in [(-18.0_f64).exp2(), (-20.0_f64).exp2()] {
        let (probe, orders) = thin_triangles(width);
        for (triangle, expected) in orders {
            let weights = triangle_barycentric_weights(probe, triangle).expect("a usable plane");
            for (got, want) in weights.into_iter().zip(expected) {
                assert!((got - want).abs() < 1e-9, "width {width}: {weights:?}");
            }
        }
    }
    // Corner sines from 8e-7 down to 1.8e-8: no usable plane.
    for width in [(-23.0_f64).exp2(), (-26.0_f64).exp2()] {
        let (probe, orders) = thin_triangles(width);
        for (triangle, _) in orders {
            assert_eq!(triangle_barycentric_weights(probe, triangle), None);
        }
    }
}

#[test]
fn thin_triangle_closest_point_stays_on_the_probe_foot() {
    // Sixteenths of the plane normal (6, 2, -3).
    let lift = DVec3::new(0.375, 0.125, -0.1875);
    for (width, tolerance) in [
        ((-18.0_f64).exp2(), 1e-9),
        ((-20.0_f64).exp2(), 1e-9),
        // Edge answers: no further off than the triangle is wide.
        ((-23.0_f64).exp2(), 1e-6),
        ((-26.0_f64).exp2(), 1e-6),
    ] {
        let (foot, orders) = thin_triangles(width);
        for ([a, b, c], _) in orders {
            let closest = closest_point_on_triangle(foot + lift, a, b, c);
            assert!(
                (closest - foot).length() < tolerance,
                "width {width}: off by {}",
                (closest - foot).length()
            );
        }
    }
}

#[test]
fn a_thin_triangle_answers_the_same_for_every_vertex_order() {
    // h = 2^-10, so every input is exact. P = A/4 + B/2 + C/4 lies strictly inside the face.
    let h = 2.0_f64.powi(-10);
    let corners = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(1024.0, 0.0, 0.0),
        DVec3::new(1024.0, h, 0.0),
    ];
    let point = DVec3::new(768.0, h / 4.0, 0.0);
    let share = [0.25, 0.5, 0.25];

    for order in [
        [0, 1, 2],
        [1, 2, 0],
        [2, 0, 1],
        [0, 2, 1],
        [2, 1, 0],
        [1, 0, 2],
    ] {
        let [a, b, c] = order.map(|index| corners[index]);
        let (closest, feature) = closest_feature_on_triangle(point, a, b, c);
        assert_eq!(feature, ClosestTriangleFeature::Face, "order {order:?}");
        assert!(
            (closest - point).length() < 1e-9,
            "order {order:?}: {closest:?}"
        );
        let weights = triangle_barycentric_weights(point, [a, b, c]).expect("usable plane");
        for (slot, corner) in order.into_iter().enumerate() {
            assert!(
                (weights[slot] - share[corner]).abs() < 1e-9,
                "order {order:?}: {weights:?}"
            );
        }
    }
}

#[test]
fn audit_geometry_063_1_far_point_reaches_the_closest_edge() {
    let a = DVec3::ZERO;
    let b = DVec3::X;
    let c = DVec3::Y;
    let query = DVec3::new(1.0e17, 1.0e17, 0.0);
    let (closest, feature) = closest_feature_on_triangle(query, a, b, c);
    assert_eq!(
        feature,
        ClosestTriangleFeature::Edge(1),
        "the closest point lies on edge b-c, not at corner b"
    );
    assert!(
        (closest - DVec3::new(0.5, 0.5, 0.0)).length() < 1.0e-9,
        "expected the midpoint of b-c, got {closest:?}"
    );
}

#[test]
fn audit_geometry_063_2_barycentric_weights_ignore_a_large_plane_offset() {
    let side = 1.0e-160_f64;
    let triangle = [
        DVec3::ZERO,
        DVec3::new(side, 0.0, 0.0),
        DVec3::new(0.0, side, 0.0),
    ];
    let point = DVec3::new(0.5 * side, 0.5 * side, 1.0e160);
    let weights = triangle_barycentric_weights(point, triangle)
        .expect("a right triangle has a usable plane and finite input");
    let expected = [0.0, 0.5, 0.5];
    for (got, want) in weights.into_iter().zip(expected) {
        assert!((got - want).abs() < 1.0e-12, "weights {weights:?}");
    }
}

#[test]
fn barycentric_weights_and_closest_point_survive_extreme_scale() {
    // A right isosceles triangle (origin, +x leg, +y leg) has its largest corner at
    // the origin, 90 degrees, so sin^2 of that angle is 1 and the public contract says
    // its plane is usable at any finite scale. The probe is 0.5 a + 0.25 b + 0.25 c.
    for side in [1.0e80_f64, 1.0e-90_f64] {
        let a = DVec3::ZERO;
        let b = DVec3::new(side, 0.0, 0.0);
        let c = DVec3::new(0.0, side, 0.0);
        let point = DVec3::new(0.25 * side, 0.25 * side, 0.0);
        let weights = triangle_barycentric_weights(point, [a, b, c]).unwrap_or_else(|| {
            panic!("side {side}: largest corner sin^2 is 1, so the plane is usable")
        });
        let expected = [0.5, 0.25, 0.25];
        for (got, want) in weights.into_iter().zip(expected) {
            assert!(
                (got - want).abs() < 1e-9,
                "side {side}: weights {weights:?}, expected {expected:?}"
            );
        }
        let closest = closest_point_on_triangle(point, a, b, c);
        assert!(
            closest.distance(point) <= 1e-9 * side,
            "side {side}: the in-triangle probe snapped to {closest:?}"
        );
    }
}
