//! Visible selection batch tests: multi-layer edits, refusal rollback and undo/redo.

use glam::Vec3;

use occluview_core::{OverlayKind, ScenePickHit};

use crate::edit_mode::{EditModeController, StructuralHistoryStep};
use crate::layer_actions::LayerContextAction;

use super::{
    apply_batch, batch_scene_signature, batch_scene_with_two_layers, scene_with_two_triangles,
    select_batch_faces,
};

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
fn visible_selection_batch_refuses_deleting_every_layer() {
    let Some(mut scene) = scene_with_two_triangles() else {
        panic!("required test setup or expected result was missing");
    };
    let before = batch_scene_signature(&scene);
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    assert!(edit_mode.begin_face_selection(&scene.meshes()[0].clone(), &scene));
    assert!(edit_mode.select_all_faces());
    let Some(apply) = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::DeleteSelectedFaces,
    ) else {
        panic!("required test setup or expected result was missing");
    };
    assert!(!apply.scene_changed);
    assert_eq!(batch_scene_signature(&scene), before);
    assert_eq!(scene.meshes().len(), 1);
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
        matches!(restored, StructuralHistoryStep::Restored(_)),
        "one scene undo should restore the complete batch"
    );
    let StructuralHistoryStep::Restored(restored) = restored else {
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
    let StructuralHistoryStep::Restored(restored) = restored else {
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
        matches!(undo, StructuralHistoryStep::Restored(_)),
        "batch undo should restore the original scene"
    );
    let StructuralHistoryStep::Restored(undone) = undo else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        batch_scene_signature(&undone),
        batch_scene_signature(&original)
    );

    let redo = edit_mode.redo_last_scene_edit(&undone, focus_layer_id);
    assert!(
        matches!(redo, StructuralHistoryStep::Restored(_)),
        "batch redo should restore the complete edited scene"
    );
    let StructuralHistoryStep::Restored(redone) = redo else {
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

#[test]
fn visible_selection_batch_delete_removes_whole_selected_layer() {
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
    let surviving_id = scene.meshes()[0].id();
    let before = scene.clone();
    let Some(apply) = apply_batch(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::DeleteSelectedFaces,
    ) else {
        panic!("required test setup or expected result was missing");
    };
    assert!(apply.scene_changed);
    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(scene.meshes()[0].id(), surviving_id);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    let restored = edit_mode.undo_last_scene_edit(&scene, surviving_id);
    let StructuralHistoryStep::Restored(restored) = restored else {
        panic!("one undo restores the removed layer");
    };
    assert_eq!(
        batch_scene_signature(&restored),
        batch_scene_signature(&before)
    );
}

#[test]
fn visible_selection_batch_drops_vertex_indexed_overlays() {
    for action in [
        LayerContextAction::DeleteSelectedFaces,
        LayerContextAction::CropToSelectedFaces,
        LayerContextAction::CutSelectionToNewLayer,
        LayerContextAction::SeparateSelectedComponents,
    ] {
        let Some(mut scene) = scene_with_two_triangles() else {
            panic!("required test setup or expected result was missing");
        };
        let vertex_count = scene.meshes()[0].mesh.vertices().len();
        let colors = std::sync::Arc::new(vec![[1u8, 2, 3, 255]; vertex_count]);
        scene.meshes_mut()[0] = scene.meshes()[0]
            .clone()
            .with_overlay(OverlayKind::Paint, Some(colors));
        let layer_id = scene.meshes()[0].id();
        let mut edit_mode = EditModeController::new(4, 1_000_000);
        assert!(edit_mode.select_face_hit(
            &scene,
            ScenePickHit {
                layer_index: 0,
                layer_id,
                triangle_index: 0,
                point: Vec3::ZERO,
                distance: 1.0,
            },
        ));

        let Some(apply) = apply_batch(&mut scene, &mut edit_mode, action) else {
            panic!("required test setup or expected result was missing");
        };

        assert!(apply.scene_changed, "{action:?}");
        assert!(
            scene
                .meshes()
                .iter()
                .all(|entry| entry.overlay_kind().is_none()),
            "{action:?} must drop the vertex-indexed overlay"
        );
    }
}
