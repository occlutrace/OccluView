//! Layer-edit orchestration tests.

use super::super::{
    egui, EditModeCommand, LayerContextAction, LayerContextApply, LayerContextRequest, Scene,
};
use super::apply_visible_selected_face_mesh_edit_action_for_test;
use super::selection_ops::apply_selection_action;
use super::undo_redo::apply_layer_undo;
use super::whole_mesh::apply_layer_mesh_edit_action;
use crate::edit_mode::EditModeController;
use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, SceneMesh, ScenePickHit, Vertex};
use occluview_mesh_edit::FaceSelection;

fn vertex(x: f32, y: f32, z: f32) -> Vertex {
    Vertex::at(Vec3::new(x, y, z))
}

fn scene_with_islands() -> Option<Scene> {
    let mesh = Mesh::new(
        Some("scan".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
            vertex(1.0, 1.0, 0.0),
            vertex(4.0, 0.0, 0.0),
            vertex(5.0, 0.0, 0.0),
            vertex(4.0, 1.0, 0.0),
        ],
        vec![0, 1, 2, 1, 3, 2, 4, 5, 6],
    );
    assert!(mesh.is_ok(), "valid test mesh should construct");
    let Ok(mesh) = mesh else {
        return None;
    };
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(mesh)
            .with_transform(Affine3A::from_translation(Vec3::new(3.0, 2.0, 1.0)))
            .with_tint([0.2, 0.3, 0.4, 1.0])
            .with_opacity(0.42)
            .with_wireframe(true),
    );
    Some(scene)
}

fn scene_with_two_triangles() -> Option<Scene> {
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
    .ok()?;
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(mesh)
            .with_transform(Affine3A::from_translation(Vec3::new(3.0, 2.0, 1.0)))
            .with_tint([0.2, 0.3, 0.4, 1.0])
            .with_opacity(0.42)
            .with_wireframe(true),
    );
    Some(scene)
}

fn assert_same_color(left: [f32; 4], right: [f32; 4]) {
    assert!(
        left.into_iter()
            .zip(right)
            .all(|(lhs, rhs)| lhs.to_bits() == rhs.to_bits()),
        "colors differ: left={left:?}, right={right:?}"
    );
}

fn request(scene: &Scene, index: usize, action: LayerContextAction) -> LayerContextRequest {
    LayerContextRequest {
        index,
        layer_id: scene.meshes()[index].id(),
        action,
    }
}

fn clean_tetrahedron() -> Option<Mesh> {
    Mesh::new(
        Some("tetra".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
            vertex(0.0, 0.0, 1.0),
        ],
        vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2],
    )
    .ok()
}

fn batch_scene_with_two_layers() -> Option<Scene> {
    let mesh_a = Mesh::new(
        Some("A".into()),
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
    .ok()?;
    let mesh_b = Mesh::new(
        Some("B".into()),
        vec![
            vertex(0.0, 0.0, 1.0),
            vertex(1.0, 0.0, 1.0),
            vertex(0.0, 1.0, 1.0),
            vertex(2.0, 0.0, 1.0),
            vertex(3.0, 0.0, 1.0),
            vertex(2.0, 1.0, 1.0),
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .ok()?;
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh_a));
    scene.add(SceneMesh::new(mesh_b));
    Some(scene)
}

fn select_batch_faces(scene: &Scene, edit_mode: &mut EditModeController, triangle: usize) {
    for (index, entry) in scene.meshes().iter().enumerate() {
        assert!(edit_mode.select_face_hit(
            scene,
            ScenePickHit {
                layer_index: index,
                layer_id: entry.id(),
                triangle_index: triangle,
                point: Vec3::ZERO,
                distance: 1.0,
            },
        ));
    }
}

fn batch_scene_signature(scene: &Scene) -> Vec<(u64, usize, Vec<u32>, bool)> {
    scene
        .meshes()
        .iter()
        .map(|entry| {
            (
                entry.id().get(),
                entry.mesh.triangle_count(),
                entry.mesh.indices().to_vec(),
                entry.visible,
            )
        })
        .collect()
}

fn apply_batch(
    scene: &mut Scene,
    edit_mode: &mut EditModeController,
    action: LayerContextAction,
) -> Option<LayerContextApply> {
    let result = apply_visible_selected_face_mesh_edit_action_for_test(scene, edit_mode, action);
    assert!(result.is_ok(), "visible batch edit failed: {result:?}");
    result.ok().map(|outcome| outcome.apply)
}

/// Triangulated `cols`x`rows` quad grid on a gentle paraboloid.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::expect_used
)]
fn grid_mesh(cols: usize, rows: usize) -> Mesh {
    let mut vertices = Vec::with_capacity((cols + 1) * (rows + 1));
    for y in 0..=rows {
        for x in 0..=cols {
            let fx = x as f32;
            let fy = y as f32;
            let fz = 0.01 * (fx * fx + fy * fy);
            vertices.push(Vertex::at(Vec3::new(fx, fy, fz)));
        }
    }
    let stride = cols + 1;
    let mut indices = Vec::with_capacity(2 * cols * rows * 3);
    for y in 0..rows {
        for x in 0..cols {
            let a = (y * stride + x) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    Mesh::new(Some("grid".into()), vertices, indices).expect("valid grid mesh")
}

fn scene_with_mesh(mesh: Mesh) -> Scene {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    scene
}

/// Expand a mesh into STL-style soup: three fresh vertices per triangle.
/// Separate must weld it back to the true island count before splitting.
#[expect(clippy::cast_possible_truncation, clippy::expect_used)]
fn explode_mesh_to_soup(mesh: &Mesh) -> Mesh {
    let mut vertices = Vec::with_capacity(mesh.indices().len());
    let mut indices = Vec::with_capacity(mesh.indices().len());
    for &vi in mesh.indices() {
        indices.push(vertices.len() as u32);
        vertices.push(mesh.vertices()[vi as usize]);
    }
    Mesh::new(Some("soup".into()), vertices, indices).expect("valid soup mesh")
}

#[test]
fn visible_selection_batch_deletes_or_crops_every_visible_layer() {
    for action in [
        LayerContextAction::DeleteSelectedFaces,
        LayerContextAction::CropToSelectedFaces,
    ] {
        let Some(mut scene) = batch_scene_with_two_layers() else {
            panic!("required test setup or expected result was missing");
        };
        let mut edit_mode = EditModeController::new(4, 1_000_000);
        select_batch_faces(&scene, &mut edit_mode, 0);

        let Some(apply) = apply_batch(&mut scene, &mut edit_mode, action) else {
            panic!("required test setup or expected result was missing");
        };

        assert!(apply.scene_changed);
        assert_eq!(scene.meshes().len(), 2);
        assert_eq!(
            scene
                .meshes()
                .iter()
                .map(|entry| entry.mesh.triangle_count())
                .collect::<Vec<_>>(),
            vec![1; 2]
        );
    }
}

#[test]
fn visible_selection_batch_skips_hidden_layer_byte_for_byte() {
    let Some(mut scene) = batch_scene_with_two_layers() else {
        panic!("required test setup or expected result was missing");
    };
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    select_batch_faces(&scene, &mut edit_mode, 0);
    scene.meshes_mut()[1].visible = false;
    let hidden_before = format!("{:?}", scene.meshes()[1]);

    let result = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::DeleteSelectedFaces,
    );
    assert!(result.is_some());

    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    assert_eq!(format!("{:?}", scene.meshes()[1]), hidden_before);
}

/// Crop, Cut and Separate refuse a whole-mesh selection; Delete does not.
#[test]
fn visible_selection_batch_refuses_whole_selection_without_touching_other_layers() {
    for action in [
        LayerContextAction::CropToSelectedFaces,
        LayerContextAction::CutSelectionToNewLayer,
        LayerContextAction::SeparateSelectedComponents,
    ] {
        let Some(mut scene) = batch_scene_with_two_layers() else {
            panic!("required test setup or expected result was missing");
        };
        let mut edit_mode = EditModeController::new(4, 1_000_000);
        assert!(edit_mode.select_face_hit(
            &scene,
            ScenePickHit {
                layer_index: 0,
                layer_id: scene.meshes()[0].id(),
                triangle_index: 0,
                point: Vec3::ZERO,
                distance: 1.0,
            },
        ));
        assert!(edit_mode.begin_face_selection(&scene.meshes()[1].clone(), &scene));
        assert!(edit_mode.select_all_faces());
        let before = batch_scene_signature(&scene);

        let Some(apply) = apply_batch(&mut scene, &mut edit_mode, action) else {
            panic!("required test setup or expected result was missing");
        };

        assert!(!apply.scene_changed, "{action:?}");
        assert_eq!(batch_scene_signature(&scene), before, "{action:?}");
        assert_eq!(edit_mode.undo_layer_id(), None, "{action:?}");
    }
}

#[test]
fn visible_selection_batch_rolls_back_when_a_later_layer_fails_preflight() {
    let Some(mut scene) = batch_scene_with_two_layers() else {
        panic!("required test setup or expected result was missing");
    };
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    select_batch_faces(&scene, &mut edit_mode, 0);
    assert!(edit_mode.begin_face_selection(&scene.meshes()[1].clone(), &scene));
    assert!(edit_mode.select_all_faces());
    let before = batch_scene_signature(&scene);

    let Some(apply) = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    ) else {
        panic!("required test setup or expected result was missing");
    };

    assert!(!apply.scene_changed);
    assert_eq!(batch_scene_signature(&scene), before);
    assert_eq!(edit_mode.undo_layer_id(), None);
}

#[test]
fn visible_selection_batch_has_one_undo_for_all_layers() {
    let Some(mut scene) = batch_scene_with_two_layers() else {
        panic!("required test setup or expected result was missing");
    };
    let before = scene.clone();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    select_batch_faces(&scene, &mut edit_mode, 0);

    let result = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::DeleteSelectedFaces,
    );
    assert!(result.is_some());
    assert_eq!(edit_mode.undo_layer_id(), Some(before.meshes()[0].id()));

    let restored = edit_mode.undo_last_scene_edit(&scene, before.meshes()[0].id());
    assert!(
        matches!(
            restored,
            crate::edit_mode::StructuralHistoryStep::Restored(_)
        ),
        "one scene undo should restore the complete batch"
    );
    let crate::edit_mode::StructuralHistoryStep::Restored(restored) = restored else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        batch_scene_signature(&restored),
        batch_scene_signature(&before)
    );
}

#[test]
fn visible_selection_batch_single_layer_delete_is_one_undo() {
    let Some(mut scene) = scene_with_two_triangles() else {
        panic!("required test setup or expected result was missing");
    };
    let layer_id = scene.meshes()[0].id();
    let before = batch_scene_signature(&scene);
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    select_batch_faces(&scene, &mut edit_mode, 0);

    let Some(apply) = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::DeleteSelectedFaces,
    ) else {
        panic!("required test setup or expected result was missing");
    };

    assert!(apply.scene_changed);
    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    assert_eq!(edit_mode.undo_len(), 1);
    assert_eq!(edit_mode.undo_layer_id(), Some(layer_id));

    let restored = edit_mode.undo_last_scene_edit(&scene, layer_id);
    let crate::edit_mode::StructuralHistoryStep::Restored(restored) = restored else {
        panic!("one undo restores the single-layer batch");
    };
    assert_eq!(batch_scene_signature(&restored), before);
}

#[test]
fn visible_selection_batch_undo_redo_restores_the_complete_scene() {
    let Some(mut scene) = batch_scene_with_two_layers() else {
        panic!("required test setup or expected result was missing");
    };
    let original = scene.clone();
    let focus_layer_id = scene.meshes()[0].id();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    select_batch_faces(&scene, &mut edit_mode, 0);
    let applied = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CutSelectionToNewLayer,
    );
    assert!(applied.is_some());
    let edited_signature = batch_scene_signature(&scene);

    let undo = edit_mode.undo_last_scene_edit(&scene, focus_layer_id);
    assert!(
        matches!(undo, crate::edit_mode::StructuralHistoryStep::Restored(_)),
        "batch undo should restore the original scene"
    );
    let crate::edit_mode::StructuralHistoryStep::Restored(undone) = undo else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        batch_scene_signature(&undone),
        batch_scene_signature(&original)
    );

    let redo = edit_mode.redo_last_scene_edit(&undone, focus_layer_id);
    assert!(
        matches!(redo, crate::edit_mode::StructuralHistoryStep::Restored(_)),
        "batch redo should restore the complete edited scene"
    );
    let crate::edit_mode::StructuralHistoryStep::Restored(redone) = redo else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(batch_scene_signature(&redone), edited_signature);
}

#[test]
fn visible_selection_batch_rejects_oversized_snapshot_before_mutation() {
    let Some(mut scene) = batch_scene_with_two_layers() else {
        panic!("required test setup or expected result was missing");
    };
    let before = batch_scene_signature(&scene);
    let mut edit_mode = EditModeController::new(4, 0);
    select_batch_faces(&scene, &mut edit_mode, 0);

    let Some(apply) = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::DeleteSelectedFaces,
    ) else {
        panic!("required test setup or expected result was missing");
    };

    assert!(!apply.scene_changed);
    assert_eq!(batch_scene_signature(&scene), before);
    assert!(!edit_mode.last_edit_undoable());
    assert_eq!(edit_mode.undo_layer_id(), None);
}

#[test]
fn visible_selection_batch_cut_and_separate_keep_deterministic_source_order() {
    let Some(mut scene) = batch_scene_with_two_layers() else {
        panic!("required test setup or expected result was missing");
    };
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    select_batch_faces(&scene, &mut edit_mode, 0);
    let cut = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CutSelectionToNewLayer,
    );
    assert!(cut.is_some());
    assert_eq!(
        scene
            .meshes()
            .iter()
            .map(|entry| entry.mesh.name().unwrap_or(""))
            .collect::<Vec<_>>(),
        vec!["A", "A", "B", "B"]
    );

    let Some(mut scene) = batch_scene_with_two_layers() else {
        panic!("required test setup or expected result was missing");
    };
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    select_batch_faces(&scene, &mut edit_mode, 0);
    let separate = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    );
    assert!(separate.is_some());
    assert_eq!(
        scene
            .meshes()
            .iter()
            .map(|entry| entry.mesh.name().unwrap_or(""))
            .collect::<Vec<_>>(),
        vec!["A", "A", "B", "B"]
    );
}

mod commit;
mod context;
mod holes;
mod operations;
mod repair;
mod structural;
mod structural_perf;
