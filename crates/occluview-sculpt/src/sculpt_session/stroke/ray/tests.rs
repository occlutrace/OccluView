//! Raycast grid-walk, visible-constraint, and bucket spill tests.

use crate::sculpt_session::stroke::tests::flat_grid;

use super::*;

#[test]
fn ray_grid_walk_does_not_overflow_at_the_cell_index_limit() {
    let mut session = SculptSession::new(
        vec![
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
            1.0,
            -4_294_967_296.0,
            0.0,
            0.0,
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        session.raycast(DVec3::new(1.0, 0.25, 0.25), -DVec3::X)
    }));
    assert!(
        outcome.is_ok(),
        "an isolated distant vertex must not overflow ray bounds"
    );
    let (hit, _) = outcome.expect("no panic").expect("visible triangle");
    assert!((hit - DVec3::new(0.0, 0.25, 0.25)).length() < 1e-9);
}

#[test]
fn empty_surface_rays_return_no_hit_without_overflow() {
    for verts in [Vec::new(), vec![0.0, 0.0, 0.0]] {
        let mut session = SculptSession::new(verts, Vec::new()).expect("valid mesh fixture");
        for direction in [DVec3::X, DVec3::Z, DVec3::ONE] {
            assert!(session.raycast(DVec3::ZERO, direction).is_none());
        }
    }
}

#[test]
fn spilled_broad_triangle_obeys_near_far_and_clip_constraints() {
    let mut session = SculptSession::new(
        vec![
            0.0, 0.0, 0.0, 20_000.0, 0.0, 0.0, 0.0, 20_000.0, 0.0, 0.0, 0.0, 100.0, 1.0, 0.0,
            100.0, 0.0, 1.0, 100.0,
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("finite broad face remains a valid sculpt surface");
    assert_eq!(session.rays.spilled_triangles, vec![0]);
    assert!(!session.rays.cell_triangles.is_empty());
    let origin = DVec3::new(6_000.0, 6_000.0, 10.0);
    let direction = -DVec3::Z;

    let keep_x_from_five_thousand = [[1.0, 0.0, 0.0, -5_000.0]];
    let hit = session
        .raycast_visible(
            origin,
            direction,
            SculptRayConstraints {
                near: 9.0,
                far: 10.0,
                clip_planes: &keep_x_from_five_thousand,
            },
        )
        .expect("the spill scan keeps a hit on the visible ray interval");
    assert!((hit.0 - DVec3::new(6_000.0, 6_000.0, 0.0)).length() < 1e-9);

    assert!(
        session
            .raycast_visible(
                origin,
                direction,
                SculptRayConstraints {
                    near: 0.0,
                    far: 9.0,
                    clip_planes: &[],
                },
            )
            .is_none()
    );

    let clip_that_excludes_hit = [[1.0, 0.0, 0.0, -7_000.0]];
    assert!(
        session
            .raycast_visible(
                origin,
                direction,
                SculptRayConstraints {
                    near: 0.0,
                    far: 20.0,
                    clip_planes: &clip_that_excludes_hit,
                },
            )
            .is_none()
    );
}

#[test]
fn dda_cutover_exactly_checks_unvisited_regular_faces() {
    let mut session = SculptSession::new(
        vec![
            0.0, -1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 1_000.0, -1.0, -1.0, 1_000.0, 1.0,
            -1.0, 1_000.0, 0.0, 1.0,
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("valid sparse mesh fixture");
    assert!(session.rays.spilled_triangles.is_empty());

    let (hit, _) = session
        .raycast(DVec3::ZERO, DVec3::X)
        .expect("the distant regular face is found after DDA cutover");
    assert!((hit - DVec3::new(1_000.0, 0.0, 0.0)).length() < 1e-9);
    assert_eq!(session.hit_triangle, Some(1));
}

#[test]
fn opposite_normal_coincident_faces_choose_the_lower_triangle_id() {
    let mut session = SculptSession::new(
        vec![
            -1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 0.0, -1.0, -1.0, 0.0, 0.0, 1.0, 0.0, 1.0,
            -1.0, 0.0,
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("opposite winding faces remain valid");
    for triangles in session.rays.cell_triangles.values_mut() {
        triangles.reverse();
    }
    let (_, normal) = session
        .raycast(DVec3::Z, -DVec3::Z)
        .expect("the coincident faces are hit");

    assert_eq!(session.hit_triangle, Some(0));
    assert!(
        normal.z > 0.9,
        "lower-id face normal should win: {normal:?}"
    );
}

#[test]
fn raycast_visible_rejects_invalid_constraints() {
    let mut session = flat_grid();
    let origin = DVec3::new(0.0, 0.0, 5.0);
    let direction = -DVec3::Z;
    assert!(
        session
            .raycast_visible(origin, direction, SculptRayConstraints::default())
            .is_some()
    );
    let inverted = SculptRayConstraints {
        near: 2.0,
        far: 1.0,
        clip_planes: &[],
    };
    assert!(
        session
            .raycast_visible(origin, direction, inverted)
            .is_none()
    );
    assert_eq!(
        session.hit_triangle, None,
        "an invalid interval must clear the recorded face"
    );
    assert!(
        session
            .raycast_visible(origin, DVec3::ZERO, SculptRayConstraints::default())
            .is_none()
    );
    let nan_origin = DVec3::new(f64::NAN, 0.0, 5.0);
    assert!(
        session
            .raycast_visible(nan_origin, direction, SculptRayConstraints::default())
            .is_none()
    );
}

#[test]
fn raycast_visible_rejects_invalid_planes_and_bounds() {
    let mut session = flat_grid();
    let origin = DVec3::new(0.0, 0.0, 5.0);
    let direction = -DVec3::Z;

    let zero_normal = [[0.0, 0.0, 0.0, 1.0]];
    assert!(
        session
            .raycast_visible(
                origin,
                direction,
                SculptRayConstraints {
                    near: 0.0,
                    far: f64::INFINITY,
                    clip_planes: &zero_normal,
                },
            )
            .is_none()
    );

    let non_finite_plane = [[f64::NAN, 0.0, 0.0, 0.0]];
    assert!(
        session
            .raycast_visible(
                origin,
                direction,
                SculptRayConstraints {
                    near: 0.0,
                    far: f64::INFINITY,
                    clip_planes: &non_finite_plane,
                },
            )
            .is_none()
    );

    assert!(
        session
            .raycast_visible(
                origin,
                direction,
                SculptRayConstraints {
                    near: -1.0,
                    far: 10.0,
                    clip_planes: &[],
                },
            )
            .is_none()
    );

    assert!(
        session
            .raycast_visible(
                origin,
                direction,
                SculptRayConstraints {
                    near: 0.0,
                    far: f64::NEG_INFINITY,
                    clip_planes: &[],
                },
            )
            .is_none()
    );

    let excluding_plane = [[0.0, 0.0, 1.0, -1.0]];
    assert!(
        session
            .raycast_visible(
                origin,
                direction,
                SculptRayConstraints {
                    near: 0.0,
                    far: f64::INFINITY,
                    clip_planes: &excluding_plane,
                },
            )
            .is_none()
    );
}

#[test]
fn raycast_visible_rejects_non_finite_interval_bounds() {
    let mut session = flat_grid();
    let origin = DVec3::new(0.0, 0.0, 5.0);
    let direction = -DVec3::Z;
    for (near, far) in [
        (f64::NAN, 10.0),
        (f64::INFINITY, f64::INFINITY),
        (0.0, f64::NAN),
    ] {
        assert!(
            session
                .raycast_visible(
                    origin,
                    direction,
                    SculptRayConstraints {
                        near,
                        far,
                        clip_planes: &[],
                    },
                )
                .is_none()
        );
    }
}

#[test]
fn raycast_visible_hits_the_surface_at_a_zero_length_interval() {
    let mut session = flat_grid();
    let hit = session
        .raycast_visible(
            DVec3::new(0.0, 0.0, 5.0),
            -DVec3::Z,
            SculptRayConstraints {
                near: 5.0,
                far: 5.0,
                clip_planes: &[],
            },
        )
        .expect("a hit on the near limit is visible");
    assert!((hit.0 - DVec3::ZERO).length() < 1e-9);
}

#[test]
fn a_miss_clears_the_cached_hit_face() {
    let mut session = flat_grid();
    let origin = DVec3::new(0.0, 0.0, 5.0);
    assert!(session.raycast(origin, -DVec3::Z).is_some());
    assert!(session.hit_triangle.is_some());
    assert!(session.raycast(origin, DVec3::Z).is_none());
    assert_eq!(session.hit_triangle, None);
}

#[test]
fn a_back_facing_face_is_hit_with_its_winding_normal() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    let (hit, normal) = session
        .raycast(DVec3::new(0.2, 0.2, 1.0), -DVec3::Z)
        .expect("a back-facing triangle is visible to raycast");
    assert!((hit - DVec3::new(0.2, 0.2, 0.0)).length() < 1e-9);
    assert!(
        normal.z < -0.99,
        "the winding normal must face -Z: {normal:?}"
    );
}

#[test]
fn a_hit_beyond_the_f64_range_is_not_reported() {
    let origin = DVec3::splat(f64::MAX);
    let direction = -DVec3::ONE.normalize();
    assert_eq!(
        ray_triangle(origin, direction, DVec3::ZERO, DVec3::X, DVec3::Y),
        None
    );
}

#[test]
fn audit_sculpt_098_1_ray_with_tiny_transverse_component_hits_surface() {
    let mut session = SculptSession::new(
        vec![
            0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 2.0, 0.0, 0.0, 4.0, 0.0, 0.0, 2.0, 2.0,
            0.0,
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("valid mesh fixture");
    let direction = DVec3::new(5e-13, 0.0, -1.0);
    // Starts in cell x=0 and crosses into cell x=1 before z=0.
    let (hit, normal) = session
        .raycast(DVec3::new(2.0 - 3e-13, 1.0, 1.0), direction)
        .expect("the offset ray must hit the second triangle");
    assert!(
        (hit - DVec3::new(2.0 + 2e-13, 1.0, 0.0)).length() < 1e-11,
        "hit was {hit:?}"
    );
    assert!(normal.z > 0.99, "normal was {normal:?}");
    // Starts just outside the x=0 box border and enters through the slab.
    let (hit, _) = session
        .raycast(DVec3::new(-2e-13, 0.25, 1.0), direction)
        .expect("the border ray must hit the first triangle");
    assert!(
        (hit - DVec3::new(3e-13, 0.25, 0.0)).length() < 1e-11,
        "hit was {hit:?}"
    );
}
