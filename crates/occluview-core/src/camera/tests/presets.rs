//! Tests for camera presets and bbox framing.

use glam::Vec3;

use crate::Aabb;

use super::*;

#[test]
fn camera_presets_have_toolbar_labels() {
    let labels = CameraPreset::ALL.map(CameraPreset::label);
    assert_eq!(
        labels,
        ["Occlusal", "Buccal", "Lingual", "Mesial", "Distal"]
    );
}

#[test]
fn frame_bbox_with_zero_fovy_keeps_a_finite_eye_distance() {
    for preset in CameraPreset::ALL {
        let camera = preset.frame_bbox(cube_bbox(), 0.0);
        assert!(
            camera.distance.is_finite() && camera.distance > 0.0,
            "{preset:?}"
        );
        assert!(camera.orthographic_height.is_finite(), "{preset:?}");
        assert!(
            camera.near.is_finite() && camera.far.is_finite() && camera.far > camera.near,
            "{preset:?}"
        );
    }
}

#[test]
fn buccal_and_lingual_presets_view_from_opposite_z_sides() {
    let buccal = CameraPreset::Buccal.frame_bbox(cube_bbox(), 45.0_f32.to_radians());
    let lingual = CameraPreset::Lingual.frame_bbox(cube_bbox(), 45.0_f32.to_radians());

    assert!(
        (buccal.eye().x - buccal.target.x).abs() < 1e-4,
        "eye={}",
        buccal.eye()
    );
    assert!(
        (buccal.eye().y - buccal.target.y).abs() < 1e-4,
        "eye={}",
        buccal.eye()
    );
    assert!(
        buccal.eye().z > buccal.target.z + 10.0,
        "eye={}",
        buccal.eye()
    );

    assert!(
        (lingual.eye().x - lingual.target.x).abs() < 1e-4,
        "eye={}",
        lingual.eye()
    );
    assert!(
        (lingual.eye().y - lingual.target.y).abs() < 1e-4,
        "eye={}",
        lingual.eye()
    );
    assert!(
        lingual.eye().z < lingual.target.z - 10.0,
        "eye={}",
        lingual.eye()
    );
}

#[test]
fn mesial_and_distal_presets_view_from_opposite_x_sides() {
    let mesial = CameraPreset::Mesial.frame_bbox(cube_bbox(), 45.0_f32.to_radians());
    let distal = CameraPreset::Distal.frame_bbox(cube_bbox(), 45.0_f32.to_radians());

    assert!(mesial.eye().x > mesial.target.x + 10.0);
    assert!(distal.eye().x < distal.target.x - 10.0);
    assert!((mesial.eye().z - mesial.target.z).abs() < 1e-4);
    assert!((distal.eye().z - distal.target.z).abs() < 1e-4);
}

#[test]
fn axis_views_have_stable_labels() {
    let labels = CameraAxisView::ALL.map(CameraAxisView::label);
    assert_eq!(labels, ["+X", "-X", "+Y", "-Y", "+Z", "-Z"]);
}

#[test]
fn axis_view_directions_match_snap_eye_side() {
    for axis in CameraAxisView::ALL {
        let mut camera = Camera {
            distance: 100.0,
            yaw: 0.7,
            pitch: 0.4,
            ..Camera::default()
        };
        camera.snap_to_axis(axis);
        let eye_offset = (camera.eye() - camera.target).normalize();
        assert!(
            (eye_offset - axis.direction()).length() < 1e-4,
            "{axis:?}: eye offset {eye_offset} does not match {}",
            axis.direction()
        );
    }
}

#[test]
fn snap_to_axis_preserves_distance_and_planes() {
    let mut camera = Camera {
        target: Vec3::new(10.0, 20.0, 30.0),
        distance: 250.0,
        near: 2.5,
        far: 25_000.0,
        yaw: 0.7,
        pitch: 0.4,
        ..Camera::default()
    };

    camera.snap_to_axis(CameraAxisView::NegativeX);

    let eye = camera.eye();
    assert!(eye.x < camera.target.x - 200.0, "eye={eye}");
    assert!((eye.y - camera.target.y).abs() < 1e-3, "eye={eye}");
    assert!((eye.z - camera.target.z).abs() < 1e-3, "eye={eye}");
    assert_eq!(camera.distance, 250.0);
    assert_eq!(camera.near, 2.5);
    assert_eq!(camera.far, 25_000.0);
}

#[test]
fn snap_to_vertical_axes_uses_clamped_pitch() {
    let mut camera = Camera::default();

    camera.snap_to_axis(CameraAxisView::PositiveY);
    let top_eye = camera.eye();
    assert!(top_eye.y > camera.target.y + 90.0, "eye={top_eye}");

    camera.snap_to_axis(CameraAxisView::NegativeY);
    let bottom_eye = camera.eye();
    assert!(bottom_eye.y < camera.target.y - 90.0, "eye={bottom_eye}");
}

#[test]
fn frame_bbox_ignores_a_non_finite_bbox() {
    let infinite = Aabb::from_min_max(Vec3::splat(f32::NEG_INFINITY), Vec3::splat(f32::INFINITY));

    for preset in CameraPreset::ALL {
        assert_eq!(
            preset.frame_bbox(infinite, 45.0_f32.to_radians()),
            Camera::default()
        );
    }
}

#[test]
fn frame_bbox_rejects_a_non_finite_fovy() {
    for preset in CameraPreset::ALL {
        assert_eq!(
            preset.frame_bbox(cube_bbox(), f32::NAN),
            Camera::default(),
            "{preset:?}"
        );
        assert_eq!(
            preset.frame_bbox(cube_bbox(), f32::NEG_INFINITY),
            Camera::default(),
            "{preset:?}"
        );
    }
}

#[test]
fn frame_bbox_falls_back_to_default_when_the_bbox_radius_overflows() {
    let bbox = Aabb::from_min_max(Vec3::splat(-1.0e38), Vec3::splat(1.0e38));

    for preset in CameraPreset::ALL {
        assert_eq!(
            preset.frame_bbox(bbox, 45.0_f32.to_radians()),
            Camera::default(),
            "{preset:?}"
        );
    }
}

#[test]
fn frame_bbox_rejects_a_fovy_outside_the_supported_range() {
    for preset in CameraPreset::ALL {
        assert_eq!(
            preset.frame_bbox(cube_bbox(), -0.1),
            Camera::default(),
            "{preset:?}"
        );
        assert_eq!(
            preset.frame_bbox(cube_bbox(), core::f32::consts::PI),
            Camera::default(),
            "{preset:?}"
        );
        assert_eq!(
            preset.frame_bbox(cube_bbox(), core::f32::consts::PI + 0.1),
            Camera::default(),
            "{preset:?}"
        );
    }
}
