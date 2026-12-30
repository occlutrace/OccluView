#![expect(
    clippy::float_cmp,
    reason = "fixture positions and model matrices are exact values"
)]

use super::*;
use glam::{Affine3A, Vec3};
use occluview_core::{SceneMesh, ScenePickHit};

fn vertex(x: f32, y: f32, z: f32) -> Vertex {
    Vertex::at(Vec3::new(x, y, z)).with_normal(Vec3::Z)
}

fn two_triangle_scene() -> Scene {
    let mesh = Mesh::new(
        Some("scan".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
            vertex(2.0, 0.0, 0.0),
            vertex(3.0, 0.0, 0.0),
            vertex(2.0, 1.0, 0.0),
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("valid mesh");
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(mesh).with_transform(Affine3A::from_translation(Vec3::new(4.0, 5.0, 6.0))),
    );
    scene
}

#[test]
fn selection_overlay_source_contains_only_selected_faces() {
    let scene = two_triangle_scene();
    let layer_id = scene.meshes()[0].id();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    assert!(edit_mode.select_face_hit(
        &scene,
        ScenePickHit {
            layer_index: 0,
            layer_id,
            triangle_index: 1,
            point: Vec3::new(2.25, 0.25, 0.0),
            distance: 10.0,
        },
    ));

    let Some(overlay) = selection_overlay_for_scene(&scene, &edit_mode) else {
        panic!("selected face should create an overlay");
    };

    assert_eq!(overlay.layers.len(), 1);
    let overlay = &overlay.layers[0];
    assert_eq!(overlay.mesh.vertices().len(), 3);
    assert_eq!(overlay.mesh.indices(), &[0, 1, 2]);
    assert_eq!(overlay.mesh.vertices()[0].position, [2.0, 0.0, 0.0]);
    assert_eq!(
        overlay.uniform.model,
        Mat4::from(scene.meshes()[0].transform).to_cols_array()
    );
    assert!(overlay.uniform.opacity > 0.0 && overlay.uniform.opacity < 1.0);
    assert!(overlay.source().visible);
    assert!(!overlay.source().wireframe);
}

#[test]
fn selection_overlay_source_is_a_translucent_yellow_fill() {
    let scene = two_triangle_scene();
    let layer_id = scene.meshes()[0].id();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    assert!(edit_mode.select_face_hit(
        &scene,
        ScenePickHit {
            layer_index: 0,
            layer_id,
            triangle_index: 0,
            point: Vec3::new(0.25, 0.25, 0.0),
            distance: 10.0,
        },
    ));

    let Some(overlay) = selection_overlay_for_scene(&scene, &edit_mode) else {
        panic!("selected face should create an overlay");
    };
    let source = overlay.layers[0].source();
    let tint = overlay.layers[0].uniform.tint;
    let [red, green, blue, alpha] = tint;

    assert!(!source.wireframe, "the selection overlay must be a fill");
    assert!(
        overlay.layers[0].uniform.opacity > 0.0 && overlay.layers[0].uniform.opacity < 1.0,
        "the fill must be translucent"
    );
    assert!(
        red > 0.9 && green > 0.9 && blue < 0.1 && alpha > 0.9,
        "the fill tint must be yellow, got {tint:?}"
    );
}

#[test]
fn selection_overlay_leaves_a_users_wireframe_layer_unchanged() {
    let mut scene = two_triangle_scene();
    scene.meshes_mut()[0].wireframe = true;
    let layer_id = scene.meshes()[0].id();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    assert!(edit_mode.select_face_hit(
        &scene,
        ScenePickHit {
            layer_index: 0,
            layer_id,
            triangle_index: 0,
            point: Vec3::new(0.25, 0.25, 0.0),
            distance: 10.0,
        },
    ));

    let Some(overlay) = selection_overlay_for_scene(&scene, &edit_mode) else {
        panic!("selected face should create an overlay");
    };

    assert!(
        scene.meshes()[0].wireframe,
        "the user's wireframe layer must keep its wire"
    );
    assert!(!overlay.layers[0].source().wireframe);
}

#[test]
fn selection_overlay_source_ignores_hidden_or_stale_selection() {
    let mut scene = two_triangle_scene();
    let layer_id = scene.meshes()[0].id();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    assert!(edit_mode.select_face_hit(
        &scene,
        ScenePickHit {
            layer_index: 0,
            layer_id,
            triangle_index: 0,
            point: Vec3::new(0.25, 0.25, 0.0),
            distance: 10.0,
        },
    ));
    scene.meshes_mut()[0].visible = false;

    assert!(selection_overlay_for_scene(&scene, &edit_mode).is_none());
}

#[test]
fn builder_can_prepare_multiple_selection_layers_as_one_scene() {
    let mesh = Mesh::new(
        Some("scan".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh.clone()));
    scene.add(SceneMesh::new(mesh).with_transform(Affine3A::from_translation(Vec3::X)));
    let selections = scene
        .meshes()
        .iter()
        .map(|entry| (entry.id(), FaceSelection::new(vec![true])));

    let overlay = overlay_scene_for_selections(&scene, selections)
        .expect("selected layers should create an overlay scene");

    let sources = overlay.prepared_sources();
    assert_eq!(sources.len(), 2);
    assert!(
        sources
            .iter()
            .all(|source| source.visible && !source.wireframe)
    );
}

#[test]
fn selection_overlay_drops_a_selection_whose_length_does_not_match_the_mesh() {
    let scene = two_triangle_scene();
    let layer_id = scene.meshes()[0].id();

    let overlay =
        overlay_scene_for_selections(&scene, [(layer_id, FaceSelection::new(vec![true]))]);

    assert!(overlay.is_none());
}
