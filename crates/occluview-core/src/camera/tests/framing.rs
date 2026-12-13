use super::*;

#[test]
fn frame_occlusal_centers_on_bbox() {
    let c = Camera::default().frame_occlusal(cube_bbox(), 45.0_f32.to_radians());
    assert!((c.target - Vec3::ZERO).length() < 1e-4);
    assert!(c.distance > 10.0);
    assert_eq!(c.projection, CameraProjection::Orthographic);
    assert!(c.orthographic_height > 20.0);
}

#[test]
fn framing_resets_the_orbit_pivot_to_the_bbox_center() {
    let bbox = Aabb::from_min_max(Vec3::new(10.0, -4.0, 2.0), Vec3::new(34.0, 8.0, 18.0));
    let camera = Camera::default().frame_occlusal(bbox, 45.0_f32.to_radians());

    assert_eq!(camera.target, bbox.center());
    assert_eq!(camera.orbit_pivot, bbox.center());
}

#[test]
fn frame_occlusal_handles_empty_bbox() {
    let c = Camera::default().frame_occlusal(Aabb::EMPTY, 45.0_f32.to_radians());
    assert_eq!(c, Camera::default());
}

#[test]
fn camera_presets_have_toolbar_labels() {
    let labels = CameraPreset::ALL.map(CameraPreset::label);
    assert_eq!(
        labels,
        ["Occlusal", "Buccal", "Lingual", "Mesial", "Distal"]
    );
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
fn default_camera_uses_orthographic_projection_for_mesh_inspection() {
    let camera = Camera::default();

    assert_eq!(camera.projection, CameraProjection::Orthographic);
    assert!(camera.orthographic_height > 0.0);
}

#[test]
fn orthographic_zoom_scales_view_height_without_dolly() {
    let mut camera = Camera {
        projection: CameraProjection::Orthographic,
        distance: 200.0,
        orthographic_height: 80.0,
        near: 2.0,
        far: 20_000.0,
        ..Camera::default()
    };

    camera.zoom_by(0.5);

    assert_eq!(camera.distance, 200.0);
    assert!((camera.orthographic_height - 40.0).abs() < 1e-6);
    assert_eq!(camera.near, 2.0);
    assert_eq!(camera.far, 20_000.0);
}

#[test]
fn axis_views_have_stable_labels() {
    let labels = CameraAxisView::ALL.map(CameraAxisView::label);
    assert_eq!(labels, ["+X", "-X", "+Y", "-Y", "+Z", "-Z"]);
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
