//! Cut-disc pose, follow-mode and non-finite input tests.

use super::*;

#[test]
fn kept_side_freezes_at_plant_and_ignores_later_camera_moves() {
    let mut m = CutManipulator::default();
    m.arm();
    m.update(&CutFrameInput {
        surface_hit: hit(Vec3::ZERO, Vec3::Y),
        eye: Vec3::new(50.0, 0.0, 0.0),
        primary_pressed: true,
        primary_down: true,
        ..base()
    });
    let side_at_plant = m.clip(Vec3::new(50.0, 0.0, 0.0)).expect("clip").0;
    let side_from_far_side = m.clip(Vec3::new(-50.0, 0.0, 0.0)).expect("clip").0;
    assert_eq!(
        side_at_plant, side_from_far_side,
        "planted clip side is frozen and eye-independent"
    );
}

#[test]
fn follow_side_tracks_the_camera_but_planted_does_not() {
    let mut m = CutManipulator::default();
    m.arm();
    m.update(&CutFrameInput {
        surface_hit: hit(Vec3::ZERO, Vec3::Y),
        ..base()
    });
    let from_plus = m.clip(Vec3::new(50.0, 0.0, 0.0)).expect("clip").0;
    let from_minus = m.clip(Vec3::new(-50.0, 0.0, 0.0)).expect("clip").0;
    assert_eq!(
        from_plus, -from_minus,
        "follow clip flips with the eye (camera-facing kept side)"
    );
}

#[test]
fn follow_normal_blends_continuously_near_a_degenerate_surface_cross() {
    let right = Vec3::new(0.0, 0.0, 1.0);
    let surface = Vec3::Y;
    let nearly_down = {
        let a = (0.9e-3_f32).sqrt().asin();
        Vec3::new(0.0, -a.cos(), a.sin()).normalize()
    };
    let n_deg = follow_plane_normal(None, Vec3::ZERO, surface, nearly_down, right);
    let clearly_off = {
        let a = (1.1e-3_f32).sqrt().asin();
        Vec3::new(0.0, -a.cos(), a.sin()).normalize()
    };
    let n_ok = follow_plane_normal(None, Vec3::ZERO, surface, clearly_off, right);
    assert!((n_deg.length() - 1.0).abs() < 1e-5);
    assert!((n_ok.length() - 1.0).abs() < 1e-5);
    assert!(
        n_deg.dot(n_ok) > 0.999,
        "straddling sin^2 = 1e-3 must not snap: {n_deg} / {n_ok}"
    );
}

#[test]
fn smoothing_damps_a_normal_jump_across_a_sharp_edge() {
    let mut m = CutManipulator::default();
    m.arm();
    for _ in 0..8 {
        m.update(&CutFrameInput {
            surface_hit: hit(Vec3::ZERO, Vec3::Y),
            ..base()
        });
    }
    let n0 = m.pose().expect("pose").plane_normal;
    m.update(&CutFrameInput {
        surface_hit: hit(Vec3::ZERO, Vec3::X),
        ..base()
    });
    let n1 = m.pose().expect("pose").plane_normal;
    let step1 = n0.distance(n1);
    m.update(&CutFrameInput {
        surface_hit: hit(Vec3::ZERO, Vec3::X),
        ..base()
    });
    let n2 = m.pose().expect("pose").plane_normal;
    let step2 = n1.distance(n2);
    assert!(step1 > 1e-4, "the normal does move toward the new sample");
    assert!(
        step2 <= step1 + 1e-4,
        "each blended step must not exceed the last (no oscillation): {step1} then {step2}"
    );
    assert!((n2.length() - 1.0).abs() < 1e-5, "stays unit length");
}

#[test]
fn idle_frame_leaves_the_planted_disc_fixed() {
    let mut m = planted_off_target();
    let before = m.pose().expect("pose");
    let out = m.update(&base());
    let after = m.pose().expect("pose");
    assert_eq!(after.center, before.center, "idle must not drift center");
    assert_eq!(
        after.plane_normal, before.plane_normal,
        "idle must not drift normal"
    );
    assert!(
        !out.pose_changed(),
        "idle camera must not force a re-render"
    );
}

#[test]
fn orbit_does_not_move_the_world_fixed_disc() {
    let mut m = planted_off_target();
    let before = m.pose().expect("pose");
    let out = m.update(&orbited_frame());
    let after = m.pose().expect("pose");
    assert!(
        !out.pose_changed(),
        "a camera orbit must not re-render a world-fixed section"
    );
    assert_eq!(
        after.center, before.center,
        "orbit must not move the planted center: {} -> {}",
        before.center, after.center
    );
    assert_eq!(
        after.plane_normal, before.plane_normal,
        "orbit must not rotate the planted normal: {} -> {}",
        before.plane_normal, after.plane_normal
    );
}

#[test]
fn a_non_finite_surface_hit_never_becomes_a_poisoned_follow_pose() {
    let mut m = CutManipulator::default();
    m.arm();
    let out = m.update(&CutFrameInput {
        surface_hit: Some(SurfaceSample {
            point: Vec3::NAN,
            normal: Vec3::Y,
            arch_frame: None,
        }),
        ..base()
    });
    assert!(!out.planted());
    assert!(m.pose().is_none());
    assert!(!m.is_planted());
}

#[test]
fn a_non_finite_wheel_step_keeps_the_planted_pose_and_reports_no_change() {
    let mut m = planted();
    let before = m.pose().expect("planted pose");
    for notches in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let out = m.update(&CutFrameInput {
            wheel_notches: notches,
            ..base()
        });
        assert_eq!(m.pose(), Some(before));
        assert!(!out.pose_changed());
    }
}

#[test]
fn a_non_finite_plant_pose_is_refused_without_arming() {
    let mut m = CutManipulator::default();
    m.arm();
    let before = m.pose();
    m.plant_pose(
        crate::cut::cut_manipulator::DiscPose {
            center: Vec3::NAN,
            plane_normal: Vec3::Z,
            radius_mm: 4.0,
        },
        true,
    );
    assert!(!m.is_planted());
    assert_eq!(m.pose(), before);
}
