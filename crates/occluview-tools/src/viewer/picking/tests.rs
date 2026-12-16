//! Tests for viewport orbit, pan and picking helpers.

use occluview_core::{CameraProjection, Mesh, SceneMesh, Vertex};

use super::*;

#[test]
fn orbit_delta_from_drag_is_relative_and_unbounded() {
    let viewport = egui::vec2(400.0, 200.0);
    let right = orbit_delta_from_drag(egui::vec2(100.0, 0.0), viewport);
    let down = orbit_delta_from_drag(egui::vec2(0.0, 50.0), viewport);
    let beyond_edge = orbit_delta_from_drag(egui::vec2(360.0, 0.0), viewport);
    assert!(right.is_some(), "right should map");
    assert!(down.is_some(), "down should map");
    assert!(
        beyond_edge.is_some(),
        "large relative drags should keep rotating"
    );
    let right = right.unwrap_or(Vec2::ZERO);
    let down = down.unwrap_or(Vec2::ZERO);
    let beyond_edge = beyond_edge.unwrap_or(Vec2::ZERO);

    assert!(right.x < -1.5 && right.y.abs() < 1e-6, "right={right}");
    assert!(down.y > 0.75 && down.x.abs() < 1e-6, "down={down}");
    assert!(
        beyond_edge.x < right.x,
        "relative orbit must not clamp at a virtual trackball edge: right={right} beyond={beyond_edge}"
    );
}

#[test]
fn combined_primary_secondary_drag_pans_on_any_drag_source() {
    assert!(viewport_combined_pan_drag_active(true, true));
    assert!(!viewport_combined_pan_drag_active(true, false));
    assert!(!viewport_combined_pan_drag_active(false, true));
}

#[test]
fn orbit_starts_on_the_first_sub_threshold_pointer_motion() {
    let tiny_motion = egui::vec2(0.25, -0.1);
    assert!(viewport_orbit_drag_active(
        false,
        true,
        false,
        Some(tiny_motion)
    ));
    assert!(!viewport_orbit_drag_active(
        false,
        true,
        false,
        Some(egui::Vec2::ZERO)
    ));
    assert!(viewport_orbit_drag_active(false, true, true, None));
    assert!(!viewport_orbit_drag_active(
        true,
        true,
        true,
        Some(tiny_motion)
    ));
    assert!(
        !viewport_orbit_drag_active(false, false, true, Some(tiny_motion)),
        "releasing RMB must end orbit even if cursor capture was active"
    );
}

#[test]
fn viewport_center_pick_hits_scene_surface() {
    let camera = ortho_camera();
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    let mesh_result = Mesh::new(
        Some("surface".into()),
        vec![
            Vertex::at(Vec3::new(-10.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(10.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 10.0, 0.0)),
        ],
        vec![0, 1, 2],
    );
    assert!(mesh_result.is_ok(), "valid mesh should construct");
    let Ok(mesh) = mesh_result else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));

    let picked = pick_scene_point(&camera, viewport, viewport.center(), &scene);

    assert!(picked.is_some(), "center ray should hit surface");
    if let Some(picked) = picked {
        assert!(picked.z.abs() < 1e-3, "picked={picked}");
        assert!(picked.x.abs() < 1e-3, "picked={picked}");
    }
}

#[test]
fn viewport_center_pick_can_return_editable_scene_hit_identity() {
    let camera = ortho_camera();
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    let mesh_result = Mesh::new(
        Some("surface".into()),
        vec![
            Vertex::at(Vec3::new(-10.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(10.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 10.0, 0.0)),
        ],
        vec![0, 1, 2],
    );
    assert!(mesh_result.is_ok(), "valid mesh should construct");
    let Ok(mesh) = mesh_result else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();

    let picked = pick_scene_hit(&camera, viewport, viewport.center(), &scene);

    assert!(picked.is_some(), "center ray should hit surface");
    let Some(picked) = picked else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(picked.layer_index, layer_index);
    assert_eq!(picked.layer_id, layer_id);
    assert_eq!(picked.triangle_index, 0);
}

#[test]
fn orthographic_ray_origin_follows_pointer_in_view_plane() {
    let camera = Camera {
        target: Vec3::ZERO,
        orbit_pivot: Vec3::ZERO,
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        orientation: None,
        projection: CameraProjection::Orthographic,
        orthographic_height: 100.0,
        fovy: 80.0_f32.to_radians(),
        near: 0.1,
        far: 10_000.0,
    };
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));

    let center = viewport_ray(&camera, viewport, viewport.center());
    let right = viewport_ray(&camera, viewport, egui::pos2(300.0, 200.0));

    assert!(center.is_some(), "center ray should build");
    assert!(right.is_some(), "right ray should build");
    let Some((center_origin, center_dir)) = center else {
        panic!("required test setup or expected result was missing");
    };
    let Some((right_origin, right_dir)) = right else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(center_dir, right_dir);
    assert_ne!(center_origin, right_origin);
}

#[test]
fn non_finite_or_degenerate_ray_inputs_are_refused() {
    let camera = ortho_camera();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    assert!(viewport_ray(&camera, viewport, egui::pos2(f32::NAN, 200.0)).is_none());
    assert!(viewport_ray(&camera, viewport, egui::pos2(200.0, f32::INFINITY)).is_none());
    let bad_viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(f32::NAN, 400.0));
    assert!(viewport_ray(&camera, bad_viewport, viewport.center()).is_none());
    let bad_height = Camera {
        orthographic_height: f32::NAN,
        ..camera
    };
    assert!(viewport_ray(&bad_height, viewport, viewport.center()).is_none());
    let flat = Camera {
        orthographic_height: 0.0,
        ..camera
    };
    assert!(viewport_ray(&flat, viewport, viewport.center()).is_none());
}

#[test]
fn orthographic_scene_pick_includes_visible_geometry_behind_the_eye() -> anyhow::Result<()> {
    let camera = Camera {
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        ..Camera::default()
    };
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let mut scene = Scene::new();
    for z in [150.0, 0.0] {
        let mesh = Mesh::new(
            None,
            vec![
                Vertex::at(Vec3::new(-10.0, -10.0, z)),
                Vertex::at(Vec3::new(10.0, -10.0, z)),
                Vertex::at(Vec3::new(0.0, 10.0, z)),
            ],
            vec![0, 1, 2],
        )?;
        scene.add(SceneMesh::new(mesh));
    }
    let mut rendered_camera = camera;
    rendered_camera.fit_clip_planes_to_bbox(scene.bbox());
    let point = Vec3::new(0.0, 0.0, 150.0);
    let depth = (point - camera.eye()).dot(camera.view_direction());
    assert!(depth >= rendered_camera.near && depth <= rendered_camera.far);

    let hit = pick_scene_hit(&camera, viewport, viewport.center(), &scene)
        .ok_or_else(|| anyhow::anyhow!("the visible surface must be selectable"))?;
    assert_eq!(hit.layer_index, 0);
    assert!((hit.point - point).length() < 1e-4);
    assert!(
        (pick_scene_point(&camera, viewport, viewport.center(), &scene)
            .ok_or_else(|| anyhow::anyhow!("surface focus pick"))?
            - point)
            .length()
            < 1e-4
    );
    let target = scene.meshes()[0].id();
    assert_eq!(
        pick_layer_hit(&camera, viewport, viewport.center(), &scene, target)
            .ok_or_else(|| anyhow::anyhow!("named-layer surface pick"))?
            .layer_id,
        target
    );
    Ok(())
}

#[test]
fn pick_layer_hit_ignores_nearer_layers() -> anyhow::Result<()> {
    let camera = Camera {
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        ..Camera::default()
    };
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let mut scene = Scene::new();
    for z in [150.0, 0.0] {
        let mesh = Mesh::new(
            None,
            vec![
                Vertex::at(Vec3::new(-10.0, -10.0, z)),
                Vertex::at(Vec3::new(10.0, -10.0, z)),
                Vertex::at(Vec3::new(0.0, 10.0, z)),
            ],
            vec![0, 1, 2],
        )?;
        scene.add(SceneMesh::new(mesh));
    }
    let far = scene.meshes()[1].id();
    let hit = pick_layer_hit(&camera, viewport, viewport.center(), &scene, far)
        .ok_or_else(|| anyhow::anyhow!("named-layer surface pick"))?;
    assert_eq!(hit.layer_index, 1);
    assert_eq!(hit.layer_id, far);
    assert!((hit.point - Vec3::ZERO).length() < 1e-4);
    Ok(())
}

fn ortho_camera() -> Camera {
    Camera {
        target: Vec3::ZERO,
        orbit_pivot: Vec3::ZERO,
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        orientation: None,
        projection: CameraProjection::Orthographic,
        orthographic_height: 100.0,
        fovy: 45.0_f32.to_radians(),
        near: 0.1,
        far: 10_000.0,
    }
}

#[test]
fn world_projection_maps_target_center_to_viewport_center() {
    let camera = ortho_camera();
    let viewport = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(400.0, 200.0));

    let projected = project_world_to_viewport(&camera, viewport, Vec3::ZERO);

    assert!(projected.is_some(), "target center should project");
    let Some((screen, depth)) = projected else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        (screen.x - viewport.center().x).abs() < 1e-3,
        "screen={screen:?}"
    );
    assert!(
        (screen.y - viewport.center().y).abs() < 1e-3,
        "screen={screen:?}"
    );
    assert!(depth > 0.0, "depth should stay positive");
}

#[test]
fn non_finite_viewport_is_not_projected() {
    let camera = ortho_camera();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(f32::INFINITY, 400.0));

    assert!(project_world_to_viewport(&camera, viewport, Vec3::ZERO).is_none());
}

#[test]
fn scene_point_pick_falls_back_to_the_bounding_box_off_the_surface() {
    let camera = ortho_camera();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let mesh_result = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(-10.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(10.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 10.0, 0.0)),
        ],
        vec![0, 1, 2],
    );
    assert!(mesh_result.is_ok(), "valid mesh should construct");
    let Ok(mesh) = mesh_result else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let pointer = egui::pos2(168.0, 164.0);

    let picked = pick_scene_point(&camera, viewport, pointer, &scene);

    assert!(pick_scene_hit(&camera, viewport, pointer, &scene).is_none());
    let Some(point) = picked else {
        panic!("the bounding-box entry is returned off the surface");
    };
    assert!(
        (point - Vec3::new(-8.0, 9.0, 0.0)).length() < 1e-3,
        "point={point}"
    );
}
