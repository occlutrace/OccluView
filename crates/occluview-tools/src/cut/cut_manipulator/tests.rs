#![allow(
    clippy::expect_used,
    clippy::unnecessary_wraps,
    reason = "test helpers unwrap expected poses and return results uniformly"
)]
use super::*;

#[test]
fn magnifying_the_section_narrows_the_disc() {
    let into = radius_after_slice_zoom(8.0, 1.0, 1.15);
    assert!(into < 8.0, "magnifying must narrow the disc, got {into}");
    let out = radius_after_slice_zoom(8.0, 1.0, 1.0 / 1.15);
    assert!(out > 8.0, "pulling back must open it out, got {out}");
}

#[test]
fn the_window_and_the_disc_split_the_step_between_them() {
    let step = 1.15_f32;
    let radius = radius_after_slice_zoom(8.0, 1.0, step);
    assert!(
        (radius - 8.0 / step.sqrt()).abs() < 1e-4,
        "expected the radius divided by the square root of the step, got {radius}"
    );
    let framed_before = 1.6 * 8.0 / 1.0;
    let framed_after = 1.6 * radius / step;
    assert!(
        framed_after < framed_before,
        "magnifying has to show less of the plane: {framed_before} then {framed_after}"
    );
    assert!(
        framed_after > framed_before / (step * step),
        "one notch must not swing the framing by the square of the step: that \
         is the lurch the square root is here to avoid: {framed_after}"
    );
}

#[test]
fn the_disc_returns_to_where_it_was() {
    let there = radius_after_slice_zoom(8.0, 1.0, 1.15);
    let back = radius_after_slice_zoom(there, 1.15, 1.0);
    assert!((back - 8.0).abs() < 1e-4, "came back to {back}, not 8");
}

#[test]
fn the_disc_stays_inside_its_own_limits() {
    assert!(
        (radius_after_slice_zoom(MAX_DISC_RADIUS_MM, 1.0, 0.001) - MAX_DISC_RADIUS_MM).abs() < 1e-3
    );
    assert!(
        (radius_after_slice_zoom(MIN_DISC_RADIUS_MM, 1.0, 100.0) - MIN_DISC_RADIUS_MM).abs() < 1e-3
    );
    for (radius, before, after) in [
        (8.0, 0.0, 1.0),
        (8.0, 1.0, 0.0),
        (8.0, 1.0, -1.0),
        (8.0, f32::INFINITY, 1.0),
        (8.0, 1.0, f32::INFINITY),
        (8.0, f32::NEG_INFINITY, 1.0),
        (8.0, 1.0, f32::NEG_INFINITY),
        (f32::NAN, 1.0, 2.0),
        (8.0, f32::NAN, 2.0),
    ] {
        let held = radius_after_slice_zoom(radius, before, after);
        assert_eq!(
            held.to_bits(),
            radius.to_bits(),
            "{radius}/{before}/{after} must preserve the radius"
        );
        assert!(
            held.is_nan() == radius.is_nan(),
            "{radius}/{before}/{after} produced {held}"
        );
    }
}

use crate::cut::cut_geometry::scale_radius;
use eframe::egui::pos2;

fn base_input() -> CutFrameInput {
    CutFrameInput {
        pointer: Some(pos2(200.0, 200.0)),
        over_viewport: true,
        primary_pressed: false,
        primary_down: false,
        keys: CutKeys::NONE,
        wheel_notches: 0.0,
        eye: Vec3::new(0.0, 0.0, 100.0),
        view_dir: Vec3::NEG_Z,
        camera_right: Vec3::X,
        camera_up: Vec3::Y,
        ray_origin: Vec3::new(0.0, 0.0, 100.0),
        surface_hit: None,
        disc_center_screen: Some(pos2(200.0, 200.0)),
        disc_radius_screen: 40.0,
    }
}

fn sample(point: Vec3, normal: Vec3) -> Option<SurfaceSample> {
    Some(SurfaceSample {
        point,
        normal,
        arch_frame: None,
    })
}

fn plant(m: &mut CutManipulator) {
    m.arm();
    m.update(&CutFrameInput {
        surface_hit: sample(Vec3::ZERO, Vec3::Y),
        primary_pressed: true,
        primary_down: true,
        ..base_input()
    });
}

#[test]
fn hover_follows_the_surface_and_updates_the_pose() {
    let mut m = CutManipulator::default();
    m.arm();
    let out = m.update(&CutFrameInput {
        surface_hit: sample(Vec3::new(1.0, 2.0, 3.0), Vec3::Y),
        ..base_input()
    });
    assert!(out.pose_changed());
    let pose = m.pose().expect("follow pose");
    assert_eq!(pose.center, Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(pose.radius_mm, DEFAULT_DISC_RADIUS_MM);
}

#[test]
fn leaving_the_mesh_drops_the_follow_disc() {
    let mut m = CutManipulator::default();
    m.arm();
    m.update(&CutFrameInput {
        surface_hit: sample(Vec3::ZERO, Vec3::Y),
        ..base_input()
    });
    assert!(m.pose().is_some());
    let out = m.update(&base_input());
    assert!(out.pose_changed());
    assert!(m.pose().is_none());
}

#[test]
fn primary_press_on_the_mesh_plants_the_disc() {
    let mut m = CutManipulator::default();
    m.arm();
    let out = m.update(&CutFrameInput {
        surface_hit: sample(Vec3::ZERO, Vec3::Y),
        primary_pressed: true,
        primary_down: true,
        ..base_input()
    });
    assert!(out.planted());
    assert!(out.consumed_pointer());
    assert!(m.is_planted());
}

#[test]
fn drag_on_a_planted_disc_consumes_the_pointer_and_moves_it() {
    let mut m = CutManipulator::default();
    plant(&mut m);
    let before = m.pose().expect("pose").center;
    m.update(&CutFrameInput {
        primary_pressed: true,
        primary_down: true,
        ..base_input()
    });
    let out = m.update(&CutFrameInput {
        primary_down: true,
        ray_origin: Vec3::new(5.0, 0.0, 100.0),
        ..base_input()
    });
    assert!(out.consumed_pointer());
    assert!(out.pose_changed());
    assert!(m.pose().expect("pose").center.distance(before) > 1.0);
}

#[test]
fn focus_loss_cancels_only_the_live_disc_drag() {
    let mut m = CutManipulator::default();
    plant(&mut m);
    let before = m.pose().expect("pose");
    m.update(&CutFrameInput {
        primary_pressed: true,
        primary_down: true,
        ..base_input()
    });
    m.update(&CutFrameInput {
        primary_down: true,
        ray_origin: Vec3::new(5.0, 0.0, 100.0),
        ..base_input()
    });
    assert_ne!(m.pose(), Some(before));

    assert!(m.cancel_pointer_gesture());
    assert_eq!(m.pose(), Some(before));
    assert!(m.is_active() && m.is_planted());
    assert!(!m.cancel_pointer_gesture(), "the drag was already canceled");
}

#[test]
fn esc_ladder_planted_then_follow_then_off() {
    let mut m = CutManipulator::default();
    plant(&mut m);
    assert!(m.is_planted());
    let out = m.update(&CutFrameInput {
        keys: CutKeys::ESCAPE,
        ..base_input()
    });
    assert!(out.unplanted() && !out.exited());
    assert!(m.is_active() && !m.is_planted());
    let out = m.update(&CutFrameInput {
        keys: CutKeys::ESCAPE,
        ..base_input()
    });
    assert!(out.exited());
    assert!(!m.is_active());
}

#[test]
fn f_flips_the_kept_side_when_planted() {
    let mut m = CutManipulator::default();
    plant(&mut m);
    let before = m.clip(Vec3::new(0.0, 0.0, 100.0)).expect("clip");
    m.update(&CutFrameInput {
        keys: CutKeys::FLIP,
        ..base_input()
    });
    let after = m.clip(Vec3::new(0.0, 0.0, 100.0)).expect("clip");
    assert_eq!(after.0, -before.0);
    assert_eq!(after.1, -before.1);
}

#[test]
fn wheel_scales_the_planted_radius() {
    let mut m = CutManipulator::default();
    plant(&mut m);
    let r0 = m.pose().expect("pose").radius_mm;
    m.update(&CutFrameInput {
        wheel_notches: 2.0,
        ..base_input()
    });
    let r1 = m.pose().expect("pose").radius_mm;
    assert!(r1 > r0);
    assert!((r1 - scale_radius(r0, 2.0)).abs() < 1e-4);
}

#[test]
fn explicit_radius_updates_a_planted_disc_without_rearming_or_clamping_to_wheel_minimum() {
    let mut m = CutManipulator::default();
    plant(&mut m);

    assert!(m.set_radius_mm(0.75));
    assert!(m.is_planted());
    assert_eq!(
        m.pose().expect("pose").radius_mm.to_bits(),
        0.75_f32.to_bits()
    );
    assert!(!m.set_radius_mm(f32::NAN));
    assert!(!m.set_radius_mm(0.0));
}

#[test]
fn plant_pose_produces_a_world_fixed_planted_disc() {
    let mut m = CutManipulator::default();
    m.arm();
    let pose = DiscPose {
        center: Vec3::new(4.0, -1.0, 2.0),
        plane_normal: Vec3::new(0.0, 0.0, 1.0),
        radius_mm: 5.0,
    };
    m.plant_pose(pose, true);
    assert!(m.is_planted());
    assert_eq!(m.pose().expect("pose"), pose);
    let out = m.update(&CutFrameInput {
        camera_right: Vec3::NEG_Z,
        view_dir: Vec3::NEG_X,
        ..base_input()
    });
    assert!(
        !out.pose_changed(),
        "orbit must not sweep a planted probe disc"
    );
    assert_eq!(m.pose().expect("pose"), pose);
}

#[test]
fn follow_keeps_the_camera_side() {
    let mut m = CutManipulator::default();
    m.arm();
    m.update(&CutFrameInput {
        surface_hit: sample(Vec3::ZERO, Vec3::Y),
        ..base_input()
    });
    let clip = m.clip(Vec3::new(50.0, 0.0, 0.0)).expect("clip");
    assert!(
        clip.0.x > 0.0,
        "kept normal should face the camera: {}",
        clip.0
    );
}
