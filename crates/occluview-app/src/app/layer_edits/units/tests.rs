//! Unit confirmation tests: layer unit interpretation, GLB scale, and bridge-split results.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "Unit confirmation tests assert fixture setup and expected outcomes."
)]

use std::sync::Arc;

use glam::{Affine3A, Vec3};

use occluview_core::{Mesh, SceneMesh, UnitInterpretation, Vertex};
use occluview_formats::units::{GlbScaleRecommendation, recommend_glb_scale};
use occluview_mesh_edit::{BridgeSplitReport, CoreBridgeSplitResult};

use crate::app::test_support::test_app;
use crate::bridge_split::{BridgeSplitTarget, apply_preview_to_scene};
use crate::edit_mode::{EditModeController, StructuralHistoryStep};
use crate::i18n::LocaleManager;
use crate::layer_actions::clone_layer_with_mesh;

use super::*;

fn ambiguous_layer() -> SceneMesh {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::new(0.12, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 0.08, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("finite triangle");
    SceneMesh::new(mesh).with_import_units(UnitInterpretation::ambiguous_gltf())
}

fn scaled_copy(vertices: &[Vertex], factor: f32) -> Vec<Vertex> {
    vertices
        .iter()
        .map(|vertex| Vertex {
            position: vertex.position.map(|coordinate| coordinate * factor),
            ..*vertex
        })
        .collect()
}

fn assert_layer_geometry(layer: &SceneMesh, pose: Affine3A, vertices: &[Vertex], size: Vec3) {
    assert_eq!(layer.transform, pose);
    assert_eq!(layer.mesh.vertices(), vertices);
    assert_eq!(layer.mesh.bbox().size(), size);
}

#[test]
fn explicit_units_preserve_placement_and_restore_through_history() {
    let mut app = test_app("explicit-layer-units");
    let mut scene = Scene::new();
    let layer =
        ambiguous_layer().with_transform(Affine3A::from_translation(Vec3::new(7.0, 8.0, 9.0)));
    let id = layer.id();
    let original_pose = layer.transform;
    let original_mesh = layer.mesh.as_ref().clone();
    let original_bounds = layer.import_bbox();
    let scaled_vertices = scaled_copy(original_mesh.vertices(), 1000.0);
    let scaled_size = original_mesh.bbox().size() * 1000.0;
    let preview = CoreBridgeSplitResult {
        part_a: layer.mesh.as_ref().clone(),
        part_b: layer.mesh.as_ref().clone(),
        report: BridgeSplitReport::default(),
    };
    let target = BridgeSplitTarget::capture(&layer);
    scene.add(layer);
    let split = apply_preview_to_scene(&scene, target, &preview).expect("valid split preview");
    let sibling_id = split.part_b_layer_id;
    scene = split.scene;
    scene.add(ambiguous_layer());
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene.clone()));
    let mut context = app.active_context().expect("scene");
    let request = LayerContextRequest {
        index: 0,
        layer_id: id,
        action: LayerContextAction::ConfirmMeters,
    };
    assert!(
        context
            .confirm_layer_units(&mut scene, request)
            .scene_changed
    );
    let confirmed = &scene.meshes()[0];
    assert_layer_geometry(confirmed, original_pose, &scaled_vertices, scaled_size);
    assert_eq!(confirmed.import_bbox(), original_bounds);
    assert_eq!(
        confirmed.import_units().confidence,
        UnitConfidence::ConfirmedByOperator
    );
    assert_layer_geometry(
        &scene.meshes()[1],
        original_pose,
        &scaled_vertices,
        scaled_size,
    );
    assert_eq!(scene.meshes()[1].import_units(), confirmed.import_units());
    assert_eq!(
        scene.meshes()[2].import_units().confidence,
        UnitConfidence::Ambiguous
    );
    let pose = confirmed.transform;
    assert!(
        !context
            .confirm_layer_units(&mut scene, request)
            .scene_changed
    );
    assert_layer_geometry(&scene.meshes()[0], pose, &scaled_vertices, scaled_size);
    assert!(context.document.unsaved_edit_layer_ids.contains(&id));
    assert!(
        context
            .document
            .unsaved_edit_layer_ids
            .contains(&sibling_id)
    );
    assert_unit_decision_undo_redo(
        &mut context,
        &scene,
        UnitDecisionStates {
            id,
            pose,
            original_pose,
            original_mesh: &original_mesh,
        },
    );
}

struct UnitDecisionStates<'a> {
    id: SceneMeshId,
    pose: Affine3A,
    original_pose: Affine3A,
    original_mesh: &'a Mesh,
}

fn assert_unit_decision_undo_redo(
    context: &mut SceneContext<'_>,
    scene: &Scene,
    states: UnitDecisionStates<'_>,
) {
    let original_size = states.original_mesh.bbox().size();
    let scaled_vertices = scaled_copy(states.original_mesh.vertices(), 1000.0);
    let scaled_size = original_size * 1000.0;
    let StructuralHistoryStep::Restored(restored) = context
        .document
        .edit_mode
        .undo_last_scene_edit(scene, states.id)
    else {
        panic!("unit decision must be undoable");
    };
    assert_eq!(restored.meshes()[0].transform, states.original_pose);
    assert_eq!(
        restored.meshes()[0].mesh.vertices(),
        states.original_mesh.vertices()
    );
    assert_eq!(restored.meshes()[0].mesh.bbox().size(), original_size);
    assert_eq!(
        restored.meshes()[0].import_units().confidence,
        UnitConfidence::Ambiguous
    );
    assert_eq!(restored.meshes()[1].transform, states.original_pose);
    assert_eq!(
        restored.meshes()[1].mesh.vertices(),
        states.original_mesh.vertices()
    );
    assert_eq!(restored.meshes()[1].mesh.bbox().size(), original_size);
    assert_eq!(
        restored.meshes()[1].import_units().confidence,
        UnitConfidence::Ambiguous
    );
    let StructuralHistoryStep::Restored(redone) = context
        .document
        .edit_mode
        .redo_last_scene_edit(&restored, states.id)
    else {
        panic!("unit decision must be redoable");
    };
    assert_eq!(redone.meshes()[0].transform, states.pose);
    assert_eq!(
        redone.meshes()[0].mesh.vertices(),
        scaled_vertices.as_slice()
    );
    assert_eq!(redone.meshes()[0].mesh.bbox().size(), scaled_size);
    assert_eq!(redone.meshes()[1].transform, states.pose);
    assert_eq!(
        redone.meshes()[1].mesh.vertices(),
        scaled_vertices.as_slice()
    );
    assert_eq!(redone.meshes()[1].mesh.bbox().size(), scaled_size);
    assert_eq!(
        redone.meshes()[0].import_units().confidence,
        UnitConfidence::ConfirmedByOperator
    );
}

#[test]
fn invalid_sibling_units_refuse_the_entire_source_before_history() {
    let mut app = test_app("source-units-atomic-refusal");
    let source = ambiguous_layer();
    let source_id = source.id();
    let invalid = ambiguous_layer()
        .with_source_layer_id(source_id)
        .with_import_units(UnitInterpretation {
            scale_to_mm: 0.0,
            ..UnitInterpretation::ambiguous_gltf()
        });
    let mut scene = Scene::new();
    scene.add(source);
    scene.add(invalid);
    let original: Vec<_> = scene
        .meshes()
        .iter()
        .map(|entry| (entry.transform, entry.import_units()))
        .collect();
    let mut context = app.active_context().expect("scene");
    let revision = context.document.content_revision;
    let history_len = context.document.edit_mode.undo_len();
    let request = LayerContextRequest {
        index: 0,
        layer_id: source_id,
        action: LayerContextAction::ConfirmMeters,
    };

    assert!(
        !context
            .confirm_layer_units(&mut scene, request)
            .scene_changed
    );

    let after: Vec<_> = scene
        .meshes()
        .iter()
        .map(|entry| (entry.transform, entry.import_units()))
        .collect();
    assert_eq!(after, original);
    assert_eq!(context.document.content_revision, revision);
    assert!(context.document.unsaved_edit_layer_ids.is_empty());
    assert_eq!(context.document.edit_mode.undo_len(), history_len);
    assert!(!context.document.edit_mode.is_busy());
}

#[test]
fn import_bounds_survive_other_layers_and_extracted_geometry() {
    let layer = ambiguous_layer();
    let original = layer.import_bbox();
    let mut mixed = Scene::new();
    mixed.add(layer.clone());
    mixed.add(
        SceneMesh::new(layer.mesh.clone())
            .with_transform(Affine3A::from_scale(Vec3::splat(1000.0))),
    );
    assert!(mixed.bbox().size().max_element() > 10.0);
    assert_eq!(
        recommend_glb_scale(mixed.meshes()[0].import_bbox().size().max_element()),
        GlbScaleRecommendation::MetersToMillimeters
    );
    let extracted = clone_layer_with_mesh(&layer, Mesh::empty());
    assert_eq!(extracted.import_bbox(), original);
    assert_eq!(extracted.import_units(), layer.import_units());
}

#[test]
fn unit_confirmation_without_history_discloses_that_it_cannot_be_undone() {
    let mut app = test_app("unit-confirmation-without-history");
    let mut scene = Scene::new();
    scene.add(ambiguous_layer());
    let mut context = app.active_context().expect("scene");
    context.document.edit_mode = EditModeController::new(0, 0);
    let request = LayerContextRequest {
        index: 0,
        layer_id: scene.meshes()[0].id(),
        action: LayerContextAction::ConfirmMeters,
    };

    assert!(
        context
            .confirm_layer_units(&mut scene, request)
            .scene_changed
    );
    assert_eq!(
        scene.meshes()[0].import_units().confidence,
        UnitConfidence::ConfirmedByOperator
    );
    assert!(!context.document.edit_mode.last_edit_undoable());
    let locale = LocaleManager::for_tests();
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(
            locale
                .tr_with(
                    crate::i18n::message_id!("edit-locked-status"),
                    &[(
                        "status",
                        &locale.tr(crate::i18n::message_id!("layer-units-confirmed")),
                    )],
                )
                .as_str()
        )
    );
}

#[test]
fn unit_confirmation_is_refused_while_an_edit_session_is_open() {
    let mut app = test_app("unit-confirmation-busy");
    let mut scene = Scene::new();
    scene.add(ambiguous_layer());
    let layer = scene.meshes()[0].clone();
    let mut context = app.active_context().expect("scene");
    assert!(
        context
            .document
            .edit_mode
            .begin_face_selection(&layer, &scene)
    );
    let request = LayerContextRequest {
        index: 0,
        layer_id: layer.id(),
        action: LayerContextAction::ConfirmMeters,
    };

    assert!(
        !context
            .confirm_layer_units(&mut scene, request)
            .scene_changed
    );
    assert_eq!(
        scene.meshes()[0].import_units().confidence,
        UnitConfidence::Ambiguous
    );
    assert!(context.document.unsaved_edit_layer_ids.is_empty());
    let locale = LocaleManager::for_tests();
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(
            locale
                .tr(crate::i18n::message_id!("repair-edit-busy"))
                .as_str()
        )
    );
}
