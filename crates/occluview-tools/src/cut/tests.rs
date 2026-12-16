//! Tests for the cut-disc state machine, split into gestures and pose scenarios.

#![allow(
    clippy::expect_used,
    clippy::unnecessary_wraps,
    reason = "hostile gesture fixtures unwrap expected states and return test results"
)]

use eframe::egui::pos2;
use glam::Vec3;

use crate::cut::cut_geometry::{follow_plane_normal, scale_radius};
use crate::cut::cut_manipulator::{
    CutFrameInput, CutKeys, CutManipulator, MAX_DISC_RADIUS_MM, MIN_DISC_RADIUS_MM, SurfaceSample,
};

mod cut_manipulator_gestures;
mod cut_manipulator_pose;

fn base() -> CutFrameInput {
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

fn hit(point: Vec3, normal: Vec3) -> Option<SurfaceSample> {
    Some(SurfaceSample {
        point,
        normal,
        arch_frame: None,
    })
}

/// Arm, hover the mesh and plant a disc at the origin.
fn planted() -> CutManipulator {
    let mut m = CutManipulator::default();
    m.arm();
    m.update(&CutFrameInput {
        surface_hit: hit(Vec3::ZERO, Vec3::Y),
        primary_pressed: true,
        primary_down: true,
        ..base()
    });
    assert!(m.is_planted());
    m
}

/// Press the center handle and hold it.
fn grab_center(m: &mut CutManipulator) {
    let out = m.update(&CutFrameInput {
        primary_pressed: true,
        primary_down: true,
        pointer: Some(pos2(200.0, 200.0)),
        disc_center_screen: Some(pos2(200.0, 200.0)),
        ..base()
    });
    assert!(out.consumed_pointer(), "grabbing a handle must consume");
}

/// Arm and plant a disc at x = 5.
fn planted_off_target() -> CutManipulator {
    let mut m = CutManipulator::default();
    m.arm();
    m.update(&CutFrameInput {
        surface_hit: hit(Vec3::new(5.0, 0.0, 0.0), Vec3::Y),
        primary_pressed: true,
        primary_down: true,
        ..base()
    });
    assert!(m.is_planted());
    let pose = m.pose().expect("planted pose");
    assert!(
        (pose.plane_normal - Vec3::NEG_X).length() < 1e-4,
        "sanity: planted normal is -X, got {}",
        pose.plane_normal
    );
    assert!((pose.center - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-4);
    m
}

/// A camera basis rotated 90 degrees about world Y.
fn orbited_frame() -> CutFrameInput {
    CutFrameInput {
        camera_right: Vec3::NEG_Z,
        view_dir: Vec3::NEG_X,
        ..base()
    }
}
