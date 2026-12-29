//! Tests for preview scene camera orbit, pan, zoom, focus, fit, and pointer interaction.

use glam::Vec3;
use occluview_core::{Camera, MIN_ORTHOGRAPHIC_HEIGHT_MM};

use super::*;
use crate::preview_scene::test_support::{
    binary_stl_preview_smoke_mesh, binary_stl_triangle, loaded_stl,
};

#[test]
fn preview_scene_focus_hits_visible_surface() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );
    state.camera.orbit_pivot = Vec3::new(999.0, 999.0, 999.0);

    let moved = state.focus_pointer(Vec2::new(160.0, 90.0), [320, 180]);
    assert!(moved, "center focus should hit the scene");
    assert_eq!(
        state.camera.orbit_pivot, state.camera.target,
        "a picked preview surface should become the next orbit pivot"
    );
}

#[test]
fn preview_scene_interaction_methods_report_meaningful_changes() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );

    assert!(state.orbit_drag_delta(Vec2::new(28.0, 22.0), [320, 180]));
    assert!(state.pan_drag(Vec2::new(18.0, -12.0), [320, 180]));
    assert!(state.zoom_scroll(-120.0));
}

#[test]
fn pan_drag_ignores_a_non_finite_delta() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );
    let before = state.camera;

    assert!(
        !state.pan_drag(Vec2::new(f32::NAN, 0.0), [320, 180]),
        "a non-finite drag delta must not report a camera change"
    );
    assert_eq!(
        state.camera, before,
        "a non-finite drag delta must leave the camera unchanged"
    );
}

#[test]
fn preview_orbit_uses_same_relative_motion_as_main_viewer() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );

    assert!(
        state.orbit_drag_delta(Vec2::new(900.0, 0.0), [320, 180]),
        "preview orbit should accept large relative deltas without a virtual cursor edge"
    );
    assert!(state.camera.eye().is_finite());
}

#[test]
fn preview_orbit_matches_main_viewer_direction_for_right_and_down_drags() {
    fn assert_matches_main_viewer(drag_delta_px: Vec2) {
        let mut state = loaded_stl(
            &binary_stl_triangle(),
            "preview state should load a simple STL",
        );

        let before = state.camera;
        let viewport = [320, 180];
        let viewport_vec = Vec2::new(f32::from(viewport[0]), f32::from(viewport[1]));
        let Some(orbit_delta) = orbit_delta_from_pointer_motion(drag_delta_px, viewport_vec) else {
            panic!("drag should map to a main-viewer orbit delta");
        };

        let mut reference = before;
        reference.orbit_view_by(orbit_delta.x, orbit_delta.y);

        assert!(
            state.orbit_drag_delta(drag_delta_px, viewport),
            "preview orbit should accept the drag"
        );

        let preview_eye = state.camera.eye();
        let reference_eye = reference.eye();
        assert!(
            (preview_eye - reference_eye).length() < 1e-4,
            "preview orbit must match main viewer: preview={preview_eye} reference={reference_eye}"
        );
    }

    assert_matches_main_viewer(Vec2::new(96.0, 0.0));
    assert_matches_main_viewer(Vec2::new(0.0, 64.0));
}

#[test]
fn preview_input_adapter_matches_app_for_down_and_is_symmetric_left_right() {
    fn app_camera_after(drag: Vec2, viewport_vec: Vec2, base: Camera) -> Camera {
        let mut cam = base;
        if let Some(od) = orbit_delta_from_pointer_motion(drag, viewport_vec) {
            cam.orbit_view_by(od.x, od.y);
        }
        cam
    }

    let viewport = [320u16, 180u16];
    let viewport_vec = Vec2::new(f32::from(viewport[0]), f32::from(viewport[1]));

    let fresh_preview = || {
        loaded_stl(
            &binary_stl_triangle(),
            "preview state should load a simple STL",
        )
    };

    let mut state = fresh_preview();
    let base = state.camera;
    let base_up = base.view_up();
    let down = Vec2::new(0.0, 64.0);
    assert!(
        state.orbit_drag_delta(down, viewport),
        "preview should accept the downward drag"
    );
    let app_down = app_camera_after(down, viewport_vec, base);
    assert!(
        (state.camera.eye() - app_down.eye()).length() < 1e-4,
        "preview down-drag must match app: preview={} app={}",
        state.camera.eye(),
        app_down.eye()
    );
    assert!(
        (state.camera.eye() - base.eye()).dot(base_up) > 1e-3,
        "downward drag must move the eye upward in view space: base={} now={}",
        base.eye(),
        state.camera.eye()
    );

    let mut right_state = fresh_preview();
    let mut left_state = fresh_preview();
    let base = right_state.camera;
    let base_eye = base.eye();
    let base_up = base.view_up();
    let base_forward = base.view_direction();
    let base_right = base_forward.cross(base_up).normalize_or_zero();
    assert!(right_state.orbit_drag_delta(Vec2::new(64.0, 0.0), viewport));
    assert!(left_state.orbit_drag_delta(Vec2::new(-64.0, 0.0), viewport));
    // The eye's view-up coordinate is invariant under horizontal orbit.
    assert!(
        ((right_state.camera.eye() - base_eye).dot(base_up)).abs() < 1e-4
            && ((left_state.camera.eye() - base_eye).dot(base_up)).abs() < 1e-4,
        "horizontal drags must not move the eye along screen-up"
    );
    let right_dx = (right_state.camera.eye() - base_eye).dot(base_right);
    let left_dx = (left_state.camera.eye() - base_eye).dot(base_right);
    assert!(
        right_dx.abs() > 1e-3 && (right_dx + left_dx).abs() < 1e-3,
        "left/right drags must be mirror-symmetric in yaw: right_dx={right_dx} left_dx={left_dx}"
    );
}

#[test]
fn fit_view_recenters_on_the_scene_after_panning_away() {
    let mut state = loaded_stl(
        &binary_stl_preview_smoke_mesh(),
        "preview state should load an asymmetric STL",
    );

    assert!(state.pan_drag(Vec2::new(240.0, -180.0), [320, 180]));
    assert!(state.zoom_scroll(600.0));
    state.camera.orbit_pivot = Vec3::new(999.0, 999.0, 999.0);

    assert!(state.fit_view(), "fit should succeed on a non-empty scene");
    let center = state.scene.bbox().center();
    assert!(
        (state.camera.target - center).length() < 1e-3,
        "fit should recenter the target on the scene: {} vs {center}",
        state.camera.target
    );
    assert!(
        (state.camera.orbit_pivot - center).length() < 1e-3,
        "fit should reset the orbit pivot on the scene: {} vs {center}",
        state.camera.orbit_pivot
    );
    assert!(
        state.camera.orthographic_height.is_finite() && state.camera.orthographic_height > 0.0,
        "fit should restore a sane orthographic height"
    );
}

#[test]
fn ignored_interaction_input_leaves_the_camera_unchanged() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );
    let before = state.camera;

    assert!(!state.orbit_drag_delta(Vec2::ZERO, [320, 180]));
    assert!(!state.pan_drag(Vec2::ZERO, [320, 180]));
    assert!(!state.zoom_scroll(0.0));
    assert!(!state.focus_pointer(Vec2::new(f32::NAN, 0.0), [320, 180]));
    assert_eq!(state.camera, before);
}

#[test]
fn degenerate_viewport_and_clamped_zoom_report_no_change() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );
    let before = state.camera;

    assert!(!state.orbit_drag_delta(Vec2::new(20.0, 0.0), [0, 180]));
    assert!(!state.orbit_drag_delta(Vec2::new(20.0, 0.0), [320, 0]));
    assert!(!state.pan_drag(Vec2::new(20.0, 0.0), [0, 180]));
    assert!(!state.pan_drag(Vec2::new(20.0, 0.0), [320, 0]));
    assert!(!state.focus_pointer(Vec2::new(10.0, 10.0), [0, 180]));
    assert_eq!(state.camera, before);

    state.camera.orthographic_height = MIN_ORTHOGRAPHIC_HEIGHT_MM;
    let at_minimum = state.camera;
    assert!(
        !state.zoom_scroll(120.0),
        "a zoom clamped at the minimum height must not report a change"
    );
    assert_eq!(state.camera, at_minimum);
}

#[test]
fn fit_view_reports_an_empty_scene() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );
    state.scene = occluview_core::Scene::new();
    assert!(!state.fit_view());
}

#[test]
fn fit_view_rejects_bounds_whose_framing_overflows() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );
    let mesh = occluview_core::Mesh::new(
        None,
        vec![
            occluview_core::Vertex::at(Vec3::new(1.0e38, 0.0, 0.0)),
            occluview_core::Vertex::at(Vec3::new(-1.0e38, 0.0, 0.0)),
            occluview_core::Vertex::at(Vec3::new(0.0, 1.0e38, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("large triangle mesh should build");
    let mut scene = occluview_core::Scene::new();
    scene.add(occluview_core::SceneMesh::new(mesh));
    state.scene = scene;
    let before = state.camera;

    assert!(!state.fit_view());
    assert_eq!(state.camera, before);
}

#[test]
fn focus_pointer_reports_only_a_camera_change() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );
    state.camera.orbit_pivot = Vec3::new(999.0, 999.0, 999.0);
    assert!(state.focus_pointer(Vec2::new(160.0, 90.0), [320, 180]));
    let focused = state.camera;
    assert!(!state.focus_pointer(Vec2::new(160.0, 90.0), [320, 180]));
    assert_eq!(state.camera, focused);
}

#[test]
fn fit_view_frames_the_scene_like_the_main_viewer() {
    let mut state = loaded_stl(
        &binary_stl_preview_smoke_mesh(),
        "preview state should load an asymmetric STL",
    );
    assert!(state.orbit_drag_delta(Vec2::new(64.0, 0.0), [320, 180]));
    let reference = Camera::default().frame_occlusal(state.scene.bbox(), state.camera.fovy);

    assert!(state.fit_view(), "fit should succeed on a non-empty scene");
    assert_eq!(
        state.camera, reference,
        "fit must frame and orient the scene like the main viewer"
    );
}

#[test]
fn focus_pointer_picks_visible_geometry_behind_the_eye() {
    let mut state = loaded_stl(
        &binary_stl_triangle(),
        "preview state should load a simple STL",
    );
    state.camera = Camera {
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        ..Camera::default()
    };
    let mut scene = occluview_core::Scene::new();
    for z in [150.0, 0.0] {
        let mesh = occluview_core::Mesh::new(
            None,
            vec![
                occluview_core::Vertex::at(Vec3::new(-10.0, -10.0, z)),
                occluview_core::Vertex::at(Vec3::new(10.0, -10.0, z)),
                occluview_core::Vertex::at(Vec3::new(0.0, 10.0, z)),
            ],
            vec![0, 1, 2],
        )
        .expect("fixture mesh should build");
        scene.add(occluview_core::SceneMesh::new(mesh));
    }
    state.scene = scene;

    assert!(state.focus_pointer(Vec2::new(200.0, 200.0), [400, 400]));
    assert!(
        (state.camera.orbit_pivot - Vec3::new(0.0, 0.0, 150.0)).length() < 1e-4,
        "the surface rendered behind the eye plane must stay pickable: {}",
        state.camera.orbit_pivot
    );
}
