//! Layer-context routing tests: stale requests, hidden or replaced meshes, and pending
//! Sculpt work are refused.

use std::sync::Arc;

use eframe::egui;
use glam::Vec3;

use occluview_core::{Mesh, SceneMesh, ScenePickHit};

use crate::app::OccluViewApp;
use crate::i18n::message_id;
use crate::layer_actions::{LayerContextAction, LayerContextRequest};

use super::super::apply_layer_context_action_with_status;
use super::{
    batch_scene_signature, batch_scene_with_two_layers, commit_scene, request,
    scene_with_two_triangles, select_batch_faces,
};

#[test]
fn visible_selection_context_action_refuses_stale_request() {
    for action in [
        LayerContextAction::DeleteSelectedFaces,
        LayerContextAction::CropToSelectedFaces,
        LayerContextAction::CutSelectionToNewLayer,
        LayerContextAction::SeparateSelectedComponents,
    ] {
        for out_of_range in [false, true] {
            let Some(mut scene) = batch_scene_with_two_layers() else {
                panic!("valid scene");
            };
            let before = batch_scene_signature(&scene);
            let mut app = OccluViewApp::new_for_tests(egui::Context::default());
            let Some(mut context) = app.active_context() else {
                panic!("active scene");
            };
            context.document.scene = Some(Arc::new(scene.clone()));
            select_batch_faces(&scene, &mut context.document.edit_mode, 0);
            let stale_request = LayerContextRequest {
                index: if out_of_range {
                    scene.meshes().len()
                } else {
                    0
                },
                layer_id: SceneMesh::new(Mesh::empty()).id(),
                action,
            };

            let apply = apply_layer_context_action_with_status(
                &mut context,
                &mut scene,
                &[],
                stale_request,
            );

            assert!(!apply.scene_changed, "stale {action:?} must be ignored");
            assert_eq!(batch_scene_signature(&scene), before);
            assert_eq!(context.document.edit_mode.undo_len(), 0);
            assert!(!context.document.has_unsaved_mesh_edits());
            assert_eq!(
                context
                    .document
                    .edit_mode
                    .visible_selected_face_count(&scene),
                2
            );
        }
    }
}

#[test]
fn selection_context_refuses_hidden_or_replaced_mesh() {
    for action in [
        LayerContextAction::DeleteSelectedFaces,
        LayerContextAction::CropToSelectedFaces,
        LayerContextAction::CutSelectionToNewLayer,
        LayerContextAction::SeparateSelectedComponents,
    ] {
        for hide_layer in [true, false] {
            let Some(mut scene) = scene_with_two_triangles() else {
                panic!("valid scene");
            };
            let mut app = OccluViewApp::new_for_tests(egui::Context::default());
            let Some(mut context) = app.active_context() else {
                panic!("active scene");
            };
            assert!(context.document.edit_mode.select_face_hit(
                &scene,
                ScenePickHit {
                    layer_index: 0,
                    layer_id: scene.meshes()[0].id(),
                    triangle_index: 0,
                    point: Vec3::ZERO,
                    distance: 1.0,
                },
            ));
            if hide_layer {
                scene.meshes_mut()[0].visible = false;
            } else {
                let old = &scene.meshes()[0].mesh;
                let Ok(replacement) =
                    Mesh::new(None, old.vertices().to_vec(), old.indices().to_vec())
                else {
                    panic!("replacement with the same face count");
                };
                assert_ne!(replacement.topology_id(), old.topology_id());
                scene.meshes_mut()[0].mesh = Arc::new(replacement);
            }
            assert!(
                context
                    .document
                    .edit_mode
                    .visible_selection_plan(&scene)
                    .is_empty()
            );
            let before = scene.meshes()[0].mesh.clone();
            let request = request(&scene, 0, action);

            let apply =
                apply_layer_context_action_with_status(&mut context, &mut scene, &[], request);

            assert!(
                !apply.scene_changed,
                "{action:?} must use the live visible selection plan"
            );
            assert!(Arc::ptr_eq(&before, &scene.meshes()[0].mesh));
            assert_eq!(scene.meshes().len(), 1);
            assert_eq!(context.document.edit_mode.undo_len(), 0);
            assert!(!context.document.has_unsaved_mesh_edits());
        }
    }
}

#[test]
fn stale_bridge_split_request_is_rejected() {
    let Some(mut scene) = batch_scene_with_two_layers() else {
        panic!("valid scene");
    };
    let stale_request = LayerContextRequest {
        index: 0,
        layer_id: scene.meshes()[1].id(),
        action: LayerContextAction::BridgeSplit,
    };
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));

    let apply =
        apply_layer_context_action_with_status(&mut context, &mut scene, &[], stale_request);

    assert!(!apply.scene_changed);
    assert!(
        !context.tools.bridge_split_active(),
        "a request whose layer id is not at the requested index must not open Bridge Split"
    );
}

#[test]
fn layer_context_mesh_edit_waits_for_pending_sculpt() {
    let mut scene = commit_scene().expect("valid scene");
    let before = scene.meshes()[0].mesh.clone();
    let request = LayerContextRequest {
        index: 0,
        layer_id: scene.meshes()[0].id(),
        action: LayerContextAction::InvertNormals,
    };
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let mut context = app.active_context().expect("active scene");
    context.document.scene = Some(Arc::new(scene.clone()));
    let _ = context
        .tools
        .sculpt
        .queue_preparation(Arc::new(scene.clone()), 0);
    assert!(
        context
            .tools
            .sculpt
            .pending_matches(request.layer_id, before.topology_id())
    );
    assert!(context.tools.sculpt.is_busy());
    assert!(!context.document.edit_mode.is_busy());

    let apply = apply_layer_context_action_with_status(&mut context, &mut scene, &[], request);

    assert!(
        !apply.scene_changed,
        "mesh edits must wait for Sculpt to settle"
    );
    assert!(Arc::ptr_eq(&before, &scene.meshes()[0].mesh));
    assert_eq!(context.document.edit_mode.undo_len(), 0);
    assert!(!context.document.has_unsaved_mesh_edits());
    let expected = context.ui.locale.tr(message_id!("sculpt-finishing"));
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(expected.as_str())
    );
}
