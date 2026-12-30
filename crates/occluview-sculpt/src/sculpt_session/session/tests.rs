use glam::DVec3;

use crate::SculptInputError;

use super::*;

#[test]
fn session_construction_refuses_invalid_corners_without_panicking() {
    let outcome =
        std::panic::catch_unwind(|| SculptSession::new(vec![0.0, 0.0, 0.0], vec![0, 1, 2]));
    assert!(
        outcome.is_ok(),
        "invalid triangle corners must return an error"
    );
    assert!(matches!(
        outcome,
        Ok(Err(SculptInputError::InvalidTriangleIndex))
    ));
}

#[test]
fn session_construction_checks_complete_finite_mesh_buffers() {
    let triangle = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    for (positions, corners, expected) in [
        (vec![0.0], vec![], SculptInputError::IncompletePositions),
        (
            triangle.clone(),
            vec![0, 1],
            SculptInputError::IncompleteTriangles,
        ),
        (
            vec![f32::NAN, 0.0, 0.0],
            vec![],
            SculptInputError::NonFinitePositions,
        ),
        (
            vec![f32::INFINITY, 0.0, 0.0],
            vec![],
            SculptInputError::NonFinitePositions,
        ),
        (
            triangle.clone(),
            vec![0, 1, u32::MAX],
            SculptInputError::InvalidTriangleIndex,
        ),
    ] {
        assert_eq!(
            SurfaceTopology::new(&positions, &corners).err(),
            Some(expected)
        );
        assert_eq!(SculptSession::new(positions, corners).err(), Some(expected));
    }
    assert!(SculptSession::new(vec![], vec![]).is_ok());
    assert!(SculptSession::new(triangle, vec![0, 1, 2]).is_ok());
}

#[test]
fn prime_wall_region_computes_nothing_for_invalid_bounds() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    assert_eq!(
        session.prime_wall_region(DVec3::new(f64::NAN, 0.0, 0.0), 1.0, 8),
        0
    );
    assert_eq!(session.prime_wall_region(DVec3::ZERO, -1.0, 8), 0);
    assert_eq!(session.prime_wall_region(DVec3::ZERO, f64::INFINITY, 8), 0);
    assert_eq!(session.prime_wall_region(DVec3::ZERO, 1.0, 0), 0);
}

#[test]
fn set_dab_axis_rejects_axes_whose_length_overflows() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.set_dab_axis(Some(DVec3::splat(f64::MAX)));
    assert!(session.dab_axis.is_none());
    session.set_dab_axis(Some(DVec3::X));
    assert_eq!(session.dab_axis, Some(DVec3::X));
}

#[test]
fn audit_sculpt_097_1_sliver_display_normal_falls_back_to_brush_normal() {
    let session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0e-7, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    for vertex in 0..3u32 {
        let actual = session.display_n(vertex);
        assert!(
            (actual - DVec3::Z).length() < 1e-6,
            "display normal at vertex {vertex} was {actual:?}, expected the +Z brush normal"
        );
    }
}

#[test]
fn audit_sculpt_097_1_stale_display_normal_is_cleared() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    assert!(session.display_n(0).dot(DVec3::Z) > 0.99);
    for vertex in 0..3u32 {
        session.set_v(vertex, DVec3::ZERO);
    }
    session.refresh_all_normals();
    for vertex in 0..3u32 {
        let normal = session.display_n(vertex);
        assert!(
            normal.length() < 1e-6,
            "collapsed face kept a stale display normal at vertex {vertex}: {normal:?}"
        );
    }
}

#[test]
fn audit_sculpt_097_2_rejected_prime_leaves_wall_reading_unknown() {
    let mut session = SculptSession::new(
        vec![
            -0.1, -0.1, 0.0, 0.1, -0.1, 0.0, 0.0, 0.1, 0.0, -5.0, -5.0, -1.2, 5.0, -5.0, -1.2, 5.0,
            5.0, -1.2, -5.0, 5.0, -1.2,
        ],
        vec![0, 1, 2, 3, 5, 4, 3, 6, 5],
    )
    .expect("valid slab fixture");
    assert_eq!(session.reference_group_wall_mm(0), 10.0);
    assert_eq!(
        session.prime_wall_region(DVec3::new(f64::NAN, 0.0, 0.0), 1.0, 8),
        0
    );
    let wall = session.reference_group_wall_mm(0);
    assert_eq!(
        wall, 10.0,
        "a rejected prime must leave the wall probe unprepared; got {wall} mm"
    );
}
