//! Tests for camera clip-plane fitting to bounding boxes.

use glam::Vec3;

use crate::Aabb;

use super::*;

/// View-depth of every bbox corner along the camera's forward axis.
fn corner_view_depths(camera: &Camera, bbox: Aabb) -> [f32; 8] {
    let eye = camera.eye();
    let forward = camera.view_direction();
    let min = bbox.min;
    let max = bbox.max;
    [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(min.x, max.y, max.z),
        Vec3::new(max.x, max.y, max.z),
    ]
    .map(|corner| (corner - eye).dot(forward))
}

fn assert_all_corners_within_clip(camera: &Camera, bbox: Aabb, ctx: &str) {
    assert!(
        camera.far > camera.near,
        "{ctx}: clip span collapsed near={} far={}",
        camera.near,
        camera.far
    );
    for depth in corner_view_depths(camera, bbox) {
        assert!(
            depth >= camera.near && depth <= camera.far,
            "{ctx}: corner depth {depth} escaped clip range [{}, {}]",
            camera.near,
            camera.far
        );
    }
}

fn spread_multi_object_bbox() -> Aabb {
    Aabb::from_min_max(
        Vec3::new(-100.0, -3.0, -100.0),
        Vec3::new(100.0, 3.0, 100.0),
    )
}

#[test]
fn near_far_bracket_the_scene() {
    let bbox = cube_bbox();
    let c = Camera::default().frame_occlusal(bbox, 45.0_f32.to_radians());
    let depths = corner_view_depths(&c, bbox);
    let min_depth = depths.iter().copied().fold(f32::INFINITY, f32::min);
    let max_depth = depths.iter().copied().fold(f32::NEG_INFINITY, f32::max);

    assert!(c.near < min_depth, "near={} min_depth={min_depth}", c.near);
    assert!(c.far > max_depth, "far={} max_depth={max_depth}", c.far);
}

#[test]
fn fitted_clip_planes_keep_large_close_surfaces_inside_view() {
    let bbox = Aabb::from_min_max(
        Vec3::new(-240.0, -35.0, -180.0),
        Vec3::new(240.0, 65.0, 180.0),
    );
    let mut camera = Camera::default().frame_occlusal(bbox, 45.0_f32.to_radians());
    camera.target = Vec3::new(0.0, 62.0, 0.0);

    camera.fit_clip_planes_to_bbox(bbox);

    let min_depth = corner_view_depths(&camera, bbox)
        .into_iter()
        .fold(f32::INFINITY, f32::min);

    assert!(
        camera.near < min_depth,
        "near plane should stay in front of the closest bbox corner: near={} min_depth={}",
        camera.near,
        min_depth
    );
}

#[test]
fn clip_planes_refit_to_visible_bbox_after_camera_target_moves() {
    let bbox = Aabb::from_min_max(Vec3::new(-20.0, -8.0, 98.8), Vec3::new(20.0, 8.0, 104.0));
    let mut camera = Camera {
        target: Vec3::ZERO,
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        near: 2.0,
        far: 200.0,
        ..Camera::default()
    };

    camera.fit_clip_planes_to_bbox(bbox);

    assert!(
        camera.near < 0.5,
        "near plane should move in front of close geometry: near={}",
        camera.near
    );
    assert!(
        camera.far > 5.0,
        "far plane should still bracket bbox depth: far={}",
        camera.far
    );
}

#[test]
fn zoomed_in_multi_object_scene_never_clips_any_corner() {
    let bbox = spread_multi_object_bbox();
    let target = Vec3::new(90.0, 0.0, 90.0);

    let mut saw_corner_behind_eye = false;
    for &(yaw, pitch) in &[
        (0.0_f32, 0.6_f32),
        (0.9, 0.3),
        (-1.4, 1.1),
        (2.3, -0.4),
        (0.4, core::f32::consts::FRAC_PI_2 - 0.05),
    ] {
        for step in 0..20 {
            // Sweep from a full frame down to a close orbit behind the eye.
            let distance = 200.0 * (0.0025_f32).powf(step as f32 / 19.0);
            let mut camera = Camera {
                target,
                distance,
                yaw,
                pitch,
                ..Camera::default()
            };
            camera.set_yaw_pitch(yaw, pitch);

            camera.fit_clip_planes_to_bbox(bbox);

            let ctx = format!("yaw={yaw} pitch={pitch} distance={distance}");
            assert_all_corners_within_clip(&camera, bbox, &ctx);

            if corner_view_depths(&camera, bbox)
                .iter()
                .any(|&depth| depth < 0.0)
            {
                saw_corner_behind_eye = true;
                // Near must be allowed to go behind the eye.
                assert!(
                    camera.near < 0.0,
                    "{ctx}: near={} should follow geometry behind the eye",
                    camera.near
                );
            }
        }
    }

    assert!(
        saw_corner_behind_eye,
        "sweep never reached the condition with a corner behind the eye"
    );
}

#[test]
fn clip_planes_handle_eye_inside_bbox() {
    let bbox = Aabb::from_min_max(Vec3::splat(-50.0), Vec3::splat(50.0));
    let mut camera = Camera {
        target: Vec3::ZERO,
        distance: 5.0,
        ..Camera::default()
    };
    camera.set_yaw_pitch(0.3, 0.4);

    camera.fit_clip_planes_to_bbox(bbox);

    let depths = corner_view_depths(&camera, bbox);
    let min = depths.iter().copied().fold(f32::INFINITY, f32::min);
    let max = depths.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(min < 0.0 && max > 0.0, "eye should be inside: {depths:?}");
    assert!(
        camera.near < 0.0,
        "near must go behind the eye when the eye is inside the box: near={}",
        camera.near
    );
    assert_all_corners_within_clip(&camera, bbox, "eye-inside-bbox");
}

#[test]
fn clip_planes_handle_single_tiny_object() {
    let bbox = Aabb::from_min_max(Vec3::splat(-0.25), Vec3::splat(0.25));
    let mut camera = Camera {
        target: Vec3::ZERO,
        distance: 2.0,
        ..Camera::default()
    };
    camera.set_yaw_pitch(0.2, 0.5);

    camera.fit_clip_planes_to_bbox(bbox);

    assert!(camera.far > camera.near, "span collapsed: {camera:?}");
    assert_all_corners_within_clip(&camera, bbox, "single-tiny-object");
}

#[test]
fn clip_planes_handle_huge_scene() {
    let bbox = Aabb::from_min_max(Vec3::splat(-5_000.0), Vec3::splat(5_000.0));
    let mut camera = Camera {
        target: Vec3::new(4_800.0, 0.0, 4_800.0),
        distance: 50.0,
        ..Camera::default()
    };
    camera.set_yaw_pitch(1.1, 0.7);

    camera.fit_clip_planes_to_bbox(bbox);

    assert!(
        camera.near.is_finite() && camera.far.is_finite(),
        "{camera:?}"
    );
    assert!(camera.far > camera.near, "span collapsed: {camera:?}");
    assert_all_corners_within_clip(&camera, bbox, "huge-scene");
}

#[test]
fn clip_planes_handle_degenerate_zero_size_bbox() {
    // A single point is not `EMPTY`, so it flows through the fit path.
    let point = Vec3::new(3.0, -2.0, 7.0);
    let bbox = Aabb::from_min_max(point, point);
    assert!(!bbox.is_empty());

    let mut camera = Camera {
        target: point,
        distance: 10.0,
        ..Camera::default()
    };
    camera.set_yaw_pitch(0.0, 0.6);

    camera.fit_clip_planes_to_bbox(bbox);

    assert!(
        camera.far > camera.near,
        "degenerate box must keep a positive clip span: near={} far={}",
        camera.near,
        camera.far
    );
    assert_all_corners_within_clip(&camera, bbox, "degenerate-bbox");
}

#[test]
fn fit_clip_planes_ignores_empty_and_non_finite_input() {
    let mut camera = Camera::default();
    let planes = (camera.near, camera.far);
    camera.fit_clip_planes_to_bbox(Aabb::EMPTY);
    assert_eq!((camera.near, camera.far), planes);
    let nan_box = Aabb::from_min_max(Vec3::splat(f32::NAN), Vec3::splat(f32::NAN));
    camera.fit_clip_planes_to_bbox(nan_box);
    assert_eq!((camera.near, camera.far), planes);
    camera.target = Vec3::splat(f32::NAN);
    camera.fit_clip_planes_to_bbox(cube_bbox());
    assert_eq!((camera.near, camera.far), planes);
}

#[test]
fn fit_clip_planes_ignores_a_partially_non_finite_bbox() {
    let mut camera = Camera::default();
    let planes = (camera.near, camera.far);
    let bbox = Aabb::from_min_max(Vec3::new(f32::NAN, -1.0, -1.0), Vec3::splat(1.0));

    camera.fit_clip_planes_to_bbox(bbox);

    assert_eq!((camera.near, camera.far), planes);
}

#[test]
fn fit_clip_planes_keeps_planes_finite_when_the_bbox_radius_overflows() {
    let bbox = Aabb::from_min_max(Vec3::splat(-1.0e38), Vec3::splat(1.0e38));
    let mut camera = Camera::default();
    let planes = (camera.near, camera.far);

    camera.fit_clip_planes_to_bbox(bbox);

    assert!(
        camera.near.is_finite() && camera.far.is_finite(),
        "clip planes must stay finite: near={} far={}",
        camera.near,
        camera.far
    );
    assert_eq!((camera.near, camera.far), planes);
}

#[test]
fn fit_clip_planes_ignores_a_degenerate_view() {
    let mut camera = Camera {
        distance: 0.0,
        ..Camera::default()
    };
    let planes = (camera.near, camera.far);

    camera.fit_clip_planes_to_bbox(cube_bbox());

    assert_eq!((camera.near, camera.far), planes);
}
