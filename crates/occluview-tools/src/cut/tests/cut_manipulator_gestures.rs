//! Multi-frame gesture tests for the cut-disc state machine.

use super::*;

#[test]
fn radius_control_updates_follow_mode_without_a_hover() {
    let mut m = CutManipulator::default();
    m.arm_with_radius(12.0);
    assert!(m.pose().is_none());
    assert!(m.set_radius_mm(6.0));
    assert_eq!(m.radius_mm(), 6.0);
    m.update(&CutFrameInput {
        surface_hit: hit(Vec3::ZERO, Vec3::Y),
        ..base()
    });
    assert_eq!(m.pose().expect("follow disc").radius_mm, 6.0);
    m.disarm();
    assert!(!m.set_radius_mm(9.0));
    assert_eq!(m.radius_mm(), 6.0);
}

#[test]
fn non_finite_arm_radius_keeps_the_previous_finite_radius() {
    let mut m = CutManipulator::default();
    m.arm_with_radius(12.0);
    m.arm_with_radius(f32::NAN);
    assert_eq!(m.radius_mm(), 12.0);
    m.arm_with_radius(1_000.0);
    assert_eq!(m.radius_mm(), MAX_DISC_RADIUS_MM);
    m.arm_with_radius(-1_000.0);
    assert_eq!(m.radius_mm(), MIN_DISC_RADIUS_MM);
}

#[test]
fn ctrl_pressed_mid_translate_does_not_switch_to_tilt() {
    let mut m = planted();
    grab_center(&mut m);
    let before = m.pose().expect("pose").plane_normal;
    m.update(&CutFrameInput {
        primary_down: true,
        keys: CutKeys::CTRL,
        pointer: Some(pos2(260.0, 140.0)),
        ray_origin: Vec3::new(6.0, 6.0, 100.0),
        ..base()
    });
    let after = m.pose().expect("pose");
    assert_eq!(
        after.plane_normal, before,
        "Ctrl mid-drag must not rotate the plane (kind is frozen at grab)"
    );
    assert!(
        after.center.distance(Vec3::ZERO) > 1.0,
        "translate must still move the center"
    );
}

#[test]
fn releasing_ctrl_mid_tilt_keeps_tilting() {
    let mut m = planted();
    let out = m.update(&CutFrameInput {
        primary_pressed: true,
        primary_down: true,
        keys: CutKeys::CTRL,
        pointer: Some(pos2(230.0, 200.0)),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        ..base()
    });
    assert!(out.consumed_pointer());
    let center_before = m.pose().expect("pose").center;
    m.update(&CutFrameInput {
        primary_down: true,
        keys: CutKeys::NONE, // Ctrl released mid-drag.
        pointer: Some(pos2(200.0, 150.0)),
        ray_origin: Vec3::new(9.0, 9.0, 100.0),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        ..base()
    });
    let after = m.pose().expect("pose");
    assert_eq!(
        after.center, center_before,
        "tilt must never translate the center even after Ctrl is released"
    );
}

#[test]
fn wheel_during_translate_scales_radius_and_keeps_translating() {
    let mut m = planted();
    grab_center(&mut m);
    let r0 = m.pose().expect("pose").radius_mm;
    m.update(&CutFrameInput {
        primary_down: true,
        wheel_notches: 3.0,
        ray_origin: Vec3::new(4.0, 0.0, 100.0),
        ..base()
    });
    let p = m.pose().expect("pose");
    assert!(p.radius_mm > r0, "wheel must still size the disc mid-drag");
    assert!(
        (p.radius_mm - scale_radius(r0, 3.0)).abs() < 1e-3,
        "radius follows the clamped wheel step"
    );
    assert!(p.center.x > 1.0, "translate still tracks the pointer");
}

#[test]
fn flip_during_drag_flips_side_without_disturbing_the_drag() {
    let mut m = planted();
    grab_center(&mut m);
    let clip_before = m.clip(Vec3::new(0.0, 0.0, 100.0)).expect("clip");
    m.update(&CutFrameInput {
        primary_down: true,
        keys: CutKeys::FLIP,
        ray_origin: Vec3::new(3.0, 0.0, 100.0),
        ..base()
    });
    let clip_after = m.clip(Vec3::new(0.0, 0.0, 100.0)).expect("clip");
    assert_eq!(clip_after.0, -clip_before.0, "F must flip the kept side");
    assert!(m.is_planted());
}

#[test]
fn esc_mid_drag_aborts_the_drag_and_unplants() {
    let mut m = planted();
    grab_center(&mut m);
    let out = m.update(&CutFrameInput {
        primary_down: true,
        keys: CutKeys::ESCAPE,
        ray_origin: Vec3::new(20.0, 0.0, 100.0),
        ..base()
    });
    assert!(out.unplanted(), "first Esc steps planted -> follow");
    assert!(!out.exited());
    assert!(m.is_active() && !m.is_planted(), "now in follow, no disc");
    assert!(m.pose().is_none(), "follow pose cleared on unplant");
    let out = m.update(&CutFrameInput {
        keys: CutKeys::ESCAPE,
        primary_down: true,
        ..base()
    });
    assert!(out.exited());
    assert!(!m.is_active());
}

#[test]
fn pointer_none_mid_translate_keeps_the_disc_planted_and_alive() {
    let mut m = planted();
    grab_center(&mut m);
    let out = m.update(&CutFrameInput {
        primary_down: true,
        pointer: None,
        disc_center_screen: None,
        ray_origin: Vec3::new(2.0, 0.0, 100.0),
        ..base()
    });
    assert!(
        out.consumed_pointer(),
        "an active drag keeps owning the pointer"
    );
    assert!(m.is_planted());
}

#[test]
fn button_release_ends_the_drag_cleanly() {
    let mut m = planted();
    grab_center(&mut m);
    m.update(&CutFrameInput {
        primary_down: true,
        ray_origin: Vec3::new(7.0, 0.0, 100.0),
        ..base()
    });
    let moved = m.pose().expect("pose").center;
    assert!(moved.x > 1.0, "the held drag actually moved the disc");
    let out = m.update(&CutFrameInput {
        primary_down: false,
        ray_origin: Vec3::new(30.0, 0.0, 100.0),
        ..base()
    });
    assert!(
        out.consumed_pointer(),
        "the up-edge completes the drag gesture"
    );
    assert!(m.is_planted());
    assert_eq!(
        m.pose().expect("pose").center,
        moved,
        "release must commit the last held pose, not lurch to the up-frame ray"
    );
    let idle = m.update(&CutFrameInput {
        primary_down: true,
        ray_origin: Vec3::new(90.0, 0.0, 100.0),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        ..base()
    });
    assert!(
        !idle.consumed_pointer(),
        "no drag is armed after release, so the pointer is free"
    );
    assert_eq!(
        m.pose().expect("pose").center,
        moved,
        "a held button with no fresh grab must not resurrect the drag"
    );
}

#[test]
fn a_held_drag_without_motion_reports_no_pose_change() {
    let mut m = planted();
    grab_center(&mut m);
    let out = m.update(&CutFrameInput {
        primary_down: true,
        ..base()
    });
    assert!(
        out.consumed_pointer(),
        "the held drag still owns the pointer"
    );
    assert!(
        !out.pose_changed(),
        "an unmoved held drag must not mark the section dirty every frame"
    );
}

#[test]
fn press_off_viewport_never_plants() {
    let mut m = CutManipulator::default();
    m.arm();
    let out = m.update(&CutFrameInput {
        surface_hit: hit(Vec3::ZERO, Vec3::Y),
        primary_pressed: true,
        primary_down: true,
        over_viewport: false,
        ..base()
    });
    assert!(!out.planted());
    assert!(!m.is_planted());
    assert!(
        !out.consumed_pointer(),
        "no plant => no pointer theft off-viewport"
    );
}

#[test]
fn press_without_a_surface_hit_never_plants() {
    let mut m = CutManipulator::default();
    m.arm();
    let out = m.update(&CutFrameInput {
        surface_hit: None,
        primary_pressed: true,
        primary_down: true,
        ..base()
    });
    assert!(!out.planted() && !m.is_planted());
}

#[test]
fn primary_down_without_pressed_does_not_plant() {
    let mut m = CutManipulator::default();
    m.arm();
    let out = m.update(&CutFrameInput {
        surface_hit: hit(Vec3::new(1.0, 0.0, 0.0), Vec3::Y),
        primary_pressed: false,
        primary_down: true,
        ..base()
    });
    assert!(!out.planted(), "no press edge => follow, not plant");
    assert!(m.pose().is_some(), "still following the surface");
}

#[test]
fn wheel_radius_clamps_hard_at_both_ends() {
    let mut m = CutManipulator::default();
    m.arm();
    m.update(&CutFrameInput {
        surface_hit: hit(Vec3::ZERO, Vec3::Y),
        wheel_notches: -500.0,
        ..base()
    });
    assert_eq!(m.pose().expect("pose").radius_mm, MIN_DISC_RADIUS_MM);
    m.update(&CutFrameInput {
        surface_hit: hit(Vec3::ZERO, Vec3::Y),
        wheel_notches: 500.0,
        ..base()
    });
    assert_eq!(m.pose().expect("pose").radius_mm, MAX_DISC_RADIUS_MM);
}

#[test]
fn ctrl_press_anywhere_on_the_disc_begins_tilt_not_translate() {
    let mut m = planted();
    let out = m.update(&CutFrameInput {
        primary_pressed: true,
        primary_down: true,
        keys: CutKeys::CTRL,
        pointer: Some(pos2(200.0, 200.0)),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        ..base()
    });
    assert!(out.consumed_pointer());
    let c0 = m.pose().expect("pose").center;
    m.update(&CutFrameInput {
        primary_down: true,
        keys: CutKeys::CTRL,
        pointer: Some(pos2(240.0, 160.0)),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        ..base()
    });
    let p = m.pose().expect("pose");
    assert_eq!(p.center, c0, "tilt keeps the center fixed");
}

#[test]
fn press_that_misses_all_handles_does_not_consume() {
    let mut m = planted();
    let out = m.update(&CutFrameInput {
        primary_pressed: true,
        primary_down: true,
        pointer: Some(pos2(600.0, 600.0)),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        disc_radius_screen: 40.0,
        ..base()
    });
    assert!(
        !out.consumed_pointer(),
        "a miss must not steal the press from other tools"
    );
    assert!(m.is_planted(), "the disc stays planted, just not grabbed");
    let out2 = m.update(&CutFrameInput {
        primary_down: true,
        ray_origin: Vec3::new(99.0, 0.0, 100.0),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        ..base()
    });
    assert!(!out2.consumed_pointer(), "no phantom drag after a miss");
    assert_eq!(
        m.pose().expect("pose").center,
        Vec3::ZERO,
        "center untouched"
    );
}

#[test]
fn handles_edit_the_disc_regardless_of_camera() {
    let mut m = planted_off_target();
    m.update(&orbited_frame());
    let planted_center = m.pose().expect("pose").center;

    let grab = m.update(&CutFrameInput {
        primary_pressed: true,
        primary_down: true,
        pointer: Some(pos2(200.0, 200.0)),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        ..orbited_frame()
    });
    assert!(grab.consumed_pointer(), "the center handle must grab");
    let drag = m.update(&CutFrameInput {
        primary_down: true,
        ray_origin: Vec3::new(9.0, 4.0, 100.0),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        ..orbited_frame()
    });
    assert!(drag.pose_changed(), "the drag must move the pose");
    let edited = m.pose().expect("pose").center;
    assert!(
        edited.distance(planted_center) > 1.0,
        "the handle must move the center: {planted_center} -> {edited}"
    );

    m.update(&orbited_frame());
    let settled = m.pose().expect("pose").center;
    assert!(
        settled.distance(edited) < 1e-3,
        "an edit must not snap back: {edited} -> {settled}"
    );
}
