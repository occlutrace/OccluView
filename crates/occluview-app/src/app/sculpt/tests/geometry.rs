//! Sculpt geometry tests: ray visibility, tool axis orientation, and face normals.

use eframe::egui;
use glam::{Affine3A, Quat, Vec3};
use occluview_core::{Camera, Mesh, Scene, SceneMesh, ScenePickHit, Vertex};

use crate::sculpt::tool::SculptToolKind;

use super::super::geometry::{orient_tool_axis, sculpt_face_normal, sculpt_target};
use super::super::input::{SculptRaySample, SculptTargetRaySample};

#[test]
fn sculpt_rays_include_visible_geometry_behind_the_orbital_eye() -> anyhow::Result<()> {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(-1.0, -1.0, 150.0)),
            Vertex::at(Vec3::new(1.0, -1.0, 150.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 150.0)),
        ],
        vec![0, 1, 2],
    )?;
    mesh.warm_bvh();
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let camera = Camera {
        target: Vec3::ZERO,
        orbit_pivot: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        orientation: None,
        distance: 100.0,
        near: 0.1,
        far: 1000.0,
        orthographic_height: 10.0,
        ..Camera::default()
    };
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    assert!(crate::viewer::pick_scene_point(&camera, rect, rect.center(), &scene).is_some());
    let mut app = crate::app::test_support::test_app("sculpt-behind-eye");
    app.workspace.scenes[0].document.scene = Some(scene.into());
    app.workspace.scenes[0].render.camera = Some(camera);
    let ctx = egui::Context::default();
    let context = app
        .active_context()
        .ok_or_else(|| anyhow::anyhow!("active scene"))?;
    let hit = context
        .sculpt_surface_query(rect, rect.center())
        .ok()
        .flatten();
    assert!(
        hit.is_some(),
        "a surface visible to picking and rendering must accept a sculpt press"
    );
    let step = context
        .sculpt_pending_ray_step(
            &ctx,
            SculptTargetRaySample {
                sample: SculptRaySample::new(
                    rect,
                    rect.center(),
                    SculptToolKind::AddRemove,
                    egui::Modifiers::NONE,
                    false,
                ),
                world_to_local: Affine3A::IDENTITY,
                local_per_world: 1.0,
            },
        )
        .ok_or_else(|| anyhow::anyhow!("sculpt step"))?;
    let distance = (Vec3::new(0.0, 0.0, 150.0) - Vec3::from_array(step.origin))
        .dot(Vec3::from_array(step.direction));
    assert!(
        distance >= step.near_mm && distance <= step.far_mm,
        "worker ray must contain the visible surface"
    );
    Ok(())
}

#[test]
fn a_cold_mesh_can_be_resolved_for_background_preparation() -> anyhow::Result<()> {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )?;
    assert!(!mesh.bvh_is_ready());
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[index].id();

    assert_eq!(
        sculpt_target(&scene, Some(layer_id)),
        Some((index, layer_id))
    );
    assert!(!scene.meshes()[index].mesh.bvh_is_ready());
    Ok(())
}

#[test]
fn sculpt_target_never_substitutes_an_unavailable_edit_layer() -> anyhow::Result<()> {
    let mesh = occluview_core::test_support::quad_mesh(None)
        .ok_or_else(|| anyhow::anyhow!("quad mesh"))?;
    let mut scene = Scene::new();
    let edited = scene.add(SceneMesh::new(mesh.clone()));
    let other = scene.add(SceneMesh::new(mesh));
    let edited_id = scene.meshes()[edited].id();
    let other_id = scene.meshes()[other].id();
    scene.meshes_mut()[edited].visible = false;

    assert_eq!(sculpt_target(&scene, Some(edited_id)), None);
    assert_eq!(sculpt_target(&scene, None), Some((other, other_id)));
    scene.remove(edited);
    assert_eq!(sculpt_target(&scene, Some(edited_id)), None);
    Ok(())
}

#[test]
fn sculpt_target_rejects_a_point_cloud_or_empty_preferred_layer() -> anyhow::Result<()> {
    let mut scene = Scene::new();
    let cloud = scene.add(SceneMesh::new(Mesh::point_cloud(
        None,
        vec![Vertex::at(Vec3::ZERO)],
    )));
    let empty = scene.add(SceneMesh::new(Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        Vec::new(),
    )?));
    let cloud_id = scene.meshes()[cloud].id();
    let empty_id = scene.meshes()[empty].id();

    assert_eq!(
        sculpt_target(&scene, Some(cloud_id)),
        None,
        "a point cloud is not sculptable"
    );
    assert_eq!(
        sculpt_target(&scene, Some(empty_id)),
        None,
        "a layer with no triangles is not sculptable"
    );
    assert_eq!(
        sculpt_target(&scene, None),
        None,
        "no fallback target exists"
    );
    Ok(())
}

#[test]
fn sculpt_face_normal_flips_a_local_normal_away_from_the_camera() -> anyhow::Result<()> {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )?;
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[index].id();
    let camera = Camera {
        yaw: 0.0,
        pitch: 0.0,
        target: Vec3::ZERO,
        distance: 10.0,
        ..Camera::default()
    };
    let hit = ScenePickHit {
        layer_index: 0,
        layer_id,
        triangle_index: 0,
        point: Vec3::ZERO,
        distance: 10.0,
    };

    let normal = sculpt_face_normal(&scene, &hit, &camera, Some(Vec3::NEG_Z))
        .ok_or_else(|| anyhow::anyhow!("a finite normal faces the camera"))?;
    assert!(normal.z > 0.9);
    assert!(normal.dot((camera.eye() - hit.point).normalize_or_zero()) > 0.0);
    Ok(())
}

#[test]
fn sculpt_face_normal_rejects_a_hit_past_the_last_triangle() -> anyhow::Result<()> {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )?;
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[index].id();
    let camera = Camera {
        yaw: 0.0,
        pitch: 0.0,
        target: Vec3::ZERO,
        distance: 10.0,
        ..Camera::default()
    };
    let hit = ScenePickHit {
        layer_index: 0,
        layer_id,
        triangle_index: 1,
        point: Vec3::ZERO,
        distance: 10.0,
    };

    assert!(sculpt_face_normal(&scene, &hit, &camera, None).is_none());
    Ok(())
}

#[test]
fn sculpt_face_normal_rejects_a_stale_layer_id() -> anyhow::Result<()> {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )?;
    let mut scene = Scene::new();
    let first = scene.add(SceneMesh::new(mesh.clone()));
    let second = scene.add(SceneMesh::new(mesh));
    let stale_id = scene.meshes()[second].id();
    let camera = Camera {
        yaw: 0.0,
        pitch: 0.0,
        target: Vec3::ZERO,
        distance: 10.0,
        ..Camera::default()
    };
    let hit = ScenePickHit {
        layer_index: first,
        layer_id: stale_id,
        triangle_index: 0,
        point: Vec3::ZERO,
        distance: 10.0,
    };

    assert!(sculpt_face_normal(&scene, &hit, &camera, None).is_none());
    Ok(())
}

#[test]
fn sculpt_face_normal_accepts_a_small_uniform_scale() -> anyhow::Result<()> {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )?;
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[index].id();
    scene.meshes_mut()[index].transform = Affine3A::from_scale(Vec3::splat(0.001));
    let camera = Camera {
        yaw: 0.0,
        pitch: 0.0,
        target: Vec3::ZERO,
        distance: 10.0,
        ..Camera::default()
    };
    let hit = ScenePickHit {
        layer_index: index,
        layer_id,
        triangle_index: 0,
        point: Vec3::ZERO,
        distance: 10.0,
    };

    let normal = sculpt_face_normal(&scene, &hit, &camera, Some(Vec3::NEG_Z))
        .ok_or_else(|| anyhow::anyhow!("a small uniform scale still has a normal"))?;
    assert!(normal.z > 0.9);
    Ok(())
}

#[test]
fn orient_tool_axis_aligns_y_with_the_projected_request() {
    let oriented = orient_tool_axis(Quat::IDENTITY, Vec3::Z, Vec3::X + Vec3::Z);
    let axis = oriented * Vec3::Y;
    assert!(axis.dot(Vec3::X) > 0.9999);
    assert!(axis.dot(Vec3::Z).abs() < 1e-5);
}

#[test]
fn orient_tool_axis_returns_base_for_a_degenerate_request() {
    let base = Quat::from_rotation_z(0.25);
    assert_eq!(orient_tool_axis(base, Vec3::Z, Vec3::Z), base);
}

#[test]
fn orient_tool_axis_returns_base_for_a_zero_normal() {
    let base = Quat::from_rotation_z(0.25);
    assert_eq!(orient_tool_axis(base, Vec3::ZERO, Vec3::NEG_Y), base);
}

#[test]
fn orient_tool_axis_normalizes_a_non_unit_surface_normal() {
    let oriented = orient_tool_axis(Quat::IDENTITY, Vec3::Z * 2.0, Vec3::X);
    let axis = oriented * Vec3::Y;
    assert!((axis - Vec3::X).length() < 1e-4);
}

#[test]
fn face_normal_faces_the_parallel_viewer() -> anyhow::Result<()> {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )?;
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[index].id();
    let camera = Camera {
        yaw: 0.0,
        pitch: 0.0,
        target: Vec3::ZERO,
        distance: 100.0,
        orthographic_height: 100.0,
        ..Camera::default()
    };
    let hit = ScenePickHit {
        layer_index: index,
        layer_id,
        triangle_index: 0,
        point: Vec3::new(80.0, 0.0, 0.0),
        distance: 1.0,
    };
    let normal = sculpt_face_normal(&scene, &hit, &camera, Some(Vec3::new(1.0, 0.0, 0.2)))
        .ok_or_else(|| anyhow::anyhow!("a finite normal faces the viewer"))?;
    let toward_viewer = -camera.view_direction();
    assert!(
        normal.dot(toward_viewer) > 0.0,
        "parallel projection keeps the side facing {toward_viewer:?}, got {normal:?}"
    );
    Ok(())
}
