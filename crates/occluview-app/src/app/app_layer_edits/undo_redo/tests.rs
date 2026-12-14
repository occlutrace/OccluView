use std::collections::BTreeSet;
use std::sync::Arc;

use glam::Vec3;
use occluview_core::{Mesh, SceneMesh, ScenePickHit, Vertex};

use super::super::selection_batch::apply_visible_selected_face_mesh_edit_action_with_limit;
use super::*;
use crate::app::OccluViewApp;

#[test]
fn scene_history_marks_every_restored_mesh_unsaved() {
    for action in [
        LayerContextAction::DeleteSelectedFaces,
        LayerContextAction::CutSelectionToNewLayer,
    ] {
        let Ok(mesh) = Mesh::new(
            Some("scan".into()),
            vec![
                Vertex::at(Vec3::ZERO),
                Vertex::at(Vec3::X),
                Vertex::at(Vec3::Y),
                Vertex::at(Vec3::Z),
            ],
            vec![0, 1, 2, 0, 3, 1],
        ) else {
            panic!("valid mesh");
        };
        let mut scene = Scene::new();
        for _ in 0..3 {
            scene.add(SceneMesh::new(mesh.clone()));
        }
        let untouched_id = scene.meshes()[2].id();
        let original_ids = scene.meshes()[..2]
            .iter()
            .map(SceneMesh::id)
            .collect::<BTreeSet<_>>();
        let mut app = OccluViewApp::new_for_tests(egui::Context::default());
        let Some(mut context) = app.active_context() else {
            panic!("active scene");
        };
        context.document.scene = Some(Arc::new(scene.clone()));
        for (index, entry) in scene.meshes().iter().take(2).enumerate() {
            assert!(context.document.edit_mode.select_face_hit(
                &scene,
                ScenePickHit {
                    layer_index: index,
                    layer_id: entry.id(),
                    triangle_index: 0,
                    point: Vec3::ZERO,
                    distance: 1.0,
                },
            ));
        }
        let Ok(apply) = apply_visible_selected_face_mesh_edit_action_with_limit(
            &mut scene,
            &mut context.document.edit_mode,
            action,
            None,
        ) else {
            panic!("selection edit");
        };
        assert!(apply.apply.scene_changed);
        let edited_ids = scene
            .meshes()
            .iter()
            .map(SceneMesh::id)
            .filter(|id| *id != untouched_id)
            .collect::<BTreeSet<_>>();

        // A completed export clears dirty flags, but keeps the history.
        context.document.clear_unsaved_mesh_edits();
        assert!(
            apply_last_mesh_edit_undo_with_status(&mut context, &mut scene, &[]).scene_changed
        );
        assert_eq!(context.document.unsaved_edit_layer_ids, original_ids);

        context.document.clear_unsaved_mesh_edits();
        assert!(
            apply_last_mesh_edit_redo_with_status(&mut context, &mut scene, &[]).scene_changed
        );
        assert_eq!(context.document.unsaved_edit_layer_ids, edited_ids);
    }
}
