//! Close-Holes tests.

use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::sync::Arc;

use glam::{Affine3A, Mat3, Vec3};

use occluview_core::{
    CoreError, Mesh, Scene, SceneMesh, ScenePickHit, SourceUnit, UnitInterpretation, Vertex,
};
use occluview_mesh_edit::{FaceSelection, MeshEditReport};

use crate::app::layer_edits::{
    apply_visible_selected_face_mesh_edit_action_for_test,
    apply_visible_selected_face_mesh_edit_action_with_limit,
};
use crate::edit_mode::{EditModeController, StructuralHistoryStep};
use crate::i18n::LocaleManager;
use crate::layer_actions::LayerContextAction;

use super::super::selection_batch::SelectionBatchRefusal;
use super::super::whole_mesh::{
    apply_layer_mesh_edit, apply_layer_mesh_edit_action_with_status, close_holes_in_mesh,
    close_holes_status,
};
use super::{request, vertex};

fn scene_with_a_tube() -> Option<Scene> {
    let mut vertices = Vec::new();
    for ring in 0..2 {
        let (radius, z) = if ring == 0 { (4.0, 0.0) } else { (0.5, 2.0) };
        for step in 0..8 {
            let angle = TAU * f32::from(u8::try_from(step).unwrap_or(0)) / 8.0;
            vertices.push(vertex(radius * angle.cos(), radius * angle.sin(), z));
        }
    }
    let mut indices = Vec::new();
    for step in 0..8u32 {
        let next = (step + 1) % 8;
        let (a, b, c, d) = (step, next, 8 + step, 8 + next);
        indices.extend_from_slice(&[a, b, c, b, d, c]);
    }
    let mesh = Mesh::new(Some("tube".into()), vertices, indices).ok()?;
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    Some(scene)
}

fn bottom_rim_selection() -> FaceSelection {
    FaceSelection::new((0..16).map(|face| face % 2 == 0).collect())
}

fn boundary_edge_count(indices: &[u32]) -> usize {
    let mut edges = BTreeMap::<(u32, u32), usize>::new();
    for triangle in indices.as_chunks::<3>().0 {
        for [first, second] in [
            [triangle[0], triangle[1]],
            [triangle[1], triangle[2]],
            [triangle[2], triangle[0]],
        ] {
            let edge = if first < second {
                (first, second)
            } else {
                (second, first)
            };
            *edges.entry(edge).or_default() += 1;
        }
    }
    edges.values().filter(|count| **count == 1).count()
}

#[test]
fn close_holes_button_requires_selection_and_scopes_to_selected_rim() {
    let Some(mut scene) = scene_with_a_tube() else {
        panic!("the tube fixture must build; a test that returns here asserts nothing");
    };
    let request = request(&scene, 0, LayerContextAction::CloseHoles);
    let before = scene.meshes()[0].mesh.triangle_count();

    let no_selection = apply_layer_mesh_edit(&mut scene, request, None);
    assert!(no_selection.is_ok());
    let Ok((no_selection_apply, no_selection_report)) = no_selection else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        !no_selection_apply.scene_changed,
        "Close Holes must not widen an empty selection to the whole mesh"
    );
    assert!(no_selection_report.is_none());
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), before);

    let selection = bottom_rim_selection();
    let selected = apply_layer_mesh_edit(&mut scene, request, Some(&selection));
    assert!(selected.is_ok());
    let Ok((selected_apply, selected_report)) = selected else {
        panic!("required test setup or expected result was missing");
    };
    assert!(selected_apply.scene_changed);
    let Some(report) = selected_report else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(report.filled_holes, 1);
    assert_eq!(boundary_edge_count(scene.meshes()[0].mesh.indices()), 8);
    assert!(scene.meshes()[0].mesh.triangle_count() > before);
}

#[test]
fn close_holes_without_selection_is_a_noop() {
    let Some(mut scene) = scene_with_a_tube() else {
        panic!("the tube fixture must build; a test that returns here asserts nothing");
    };
    let request = request(&scene, 0, LayerContextAction::CloseHoles);
    let before = scene.meshes()[0].mesh.indices().to_vec();
    let result = apply_layer_mesh_edit(&mut scene, request, None);
    assert!(result.is_ok());
    let Ok((apply, report)) = result else {
        panic!("required test setup or expected result was missing");
    };
    assert!(!apply.scene_changed);
    assert!(report.is_none());
    assert_eq!(scene.meshes()[0].mesh.indices(), before.as_slice());
}

#[test]
fn mesh_editor_close_holes_requires_face_selection() {
    let Some(mut scene) = scene_with_a_tube() else {
        panic!("the tube fixture must build; a test that returns here asserts nothing");
    };
    scene.add(SceneMesh::new(scene.meshes()[0].mesh.clone()));
    let before = scene.clone();
    let mut edit_mode = EditModeController::new(4, 1_000_000);

    let result = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CloseHoles,
    );
    assert!(result.is_ok(), "mesh-editor close holes failed: {result:?}");
    let Ok(apply) = result else {
        panic!("close holes must return an outcome");
    };

    assert!(
        !apply.apply.scene_changed,
        "empty selection must be a no-op"
    );
    assert_eq!(
        scene.meshes()[0].mesh.indices(),
        before.meshes()[0].mesh.indices()
    );
    assert_eq!(
        scene.meshes()[1].mesh.indices(),
        before.meshes()[1].mesh.indices()
    );
    assert_eq!(edit_mode.undo_layer_id(), None);
}

#[test]
fn mesh_editor_close_holes_scopes_to_selected_visible_layers() {
    let Some(mut scene) = scene_with_a_tube() else {
        panic!("the tube fixture must build; a test that returns here asserts nothing");
    };
    let mut hidden_layer = SceneMesh::new(scene.meshes()[0].mesh.clone());
    hidden_layer.visible = false;
    scene.add(hidden_layer);
    let hidden_before = scene.meshes()[1].clone();
    let visible_before = scene.meshes()[0].mesh.triangle_count();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let visible = scene.meshes()[0].clone();
    assert!(edit_mode.begin_face_selection(&visible, &scene));
    for triangle_index in [0, 2, 4, 6] {
        assert!(edit_mode.select_face_hit(
            &scene,
            ScenePickHit {
                layer_index: 0,
                layer_id: visible.id(),
                triangle_index,
                point: Vec3::ZERO,
                distance: 1.0,
            },
        ));
    }

    let result = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CloseHoles,
    );
    assert!(result.is_ok(), "mesh-editor close holes failed: {result:?}");
    let Ok(apply) = result else {
        panic!("close holes must return an outcome");
    };

    assert!(apply.apply.scene_changed);
    assert!(scene.meshes()[0].mesh.triangle_count() > visible_before);
    assert_eq!(boundary_edge_count(scene.meshes()[0].mesh.indices()), 8);
    assert!(!scene.meshes()[1].visible);
    assert_eq!(scene.meshes()[1].id(), hidden_before.id());
    assert!(
        Arc::ptr_eq(&hidden_before.mesh, &scene.meshes()[1].mesh),
        "hidden layer mesh must not be replaced"
    );
    assert_eq!(
        scene.meshes()[1].mesh.indices(),
        hidden_before.mesh.indices()
    );
}

#[test]
fn close_holes_applies_healing_only_changes_in_menu_and_batch() -> Result<(), CoreError> {
    for batch in [false, true] {
        let mesh = Mesh::new(
            Some("damaged rim".into()),
            vec![
                vertex(0.0, 0.0, 0.0),
                vertex(1.0, 1.0, 0.0),
                vertex(1.0, 0.0, 0.0),
                vertex(0.0, 1.0, 0.0),
                vertex(0.5, 0.5, -1.0),
                vertex(5.0, 0.0, 0.0),
                vertex(6.0, 0.0, 0.0),
                vertex(5.0, 1.0, 0.0),
            ],
            vec![4, 0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 5, 6, 7],
        )?;
        let mut scene = Scene::new();
        scene.add(SceneMesh::new(mesh));
        let request = request(&scene, 0, LayerContextAction::CloseHoles);
        let selection = FaceSelection::new(vec![true; 5]);
        let close_result =
            close_holes_in_mesh(&scene.meshes()[0].mesh, &selection, None, Mat3::IDENTITY)?;
        assert_eq!(close_result.report.filled_holes, 0);
        assert_eq!(close_result.report.removed_triangles, 1);
        assert!(close_result.report.skipped_damaged_rims > 0);
        if batch {
            let mut controller = EditModeController::new(4, 1_000_000);
            let entry = scene.meshes()[0].clone();
            assert!(controller.begin_face_selection(&entry, &scene));
            assert!(controller.select_all_faces());
            let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
                &mut scene,
                &mut controller,
                LayerContextAction::CloseHoles,
            )?;
            assert!(
                outcome.apply.scene_changed,
                "healing is a real undoable edit without a cap"
            );
            assert_eq!(controller.undo_len(), 1);
            let restored = controller.undo_last_scene_edit(&scene, request.layer_id);
            let StructuralHistoryStep::Restored(restored) = restored else {
                panic!("a single undo restores the original surface");
            };
            assert_eq!(restored.meshes()[0].mesh.triangle_count(), 5);
        } else {
            let (apply, _) = apply_layer_mesh_edit(&mut scene, request, Some(&selection))?;
            assert!(
                apply.scene_changed,
                "healing cannot be discarded because no hole closed"
            );
        }
        assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4);
    }
    Ok(())
}

#[test]
fn close_holes_status_shows_a_fractional_rim_limit() {
    let report = MeshEditReport {
        input_vertices: 3,
        input_triangles: 1,
        output_vertices: 3,
        output_triangles: 1,
        removed_triangles: 0,
        filled_holes: 0,
        skipped_border_rims: 0,
        skipped_oversize_rims: 1,
        skipped_damaged_rims: 0,
        skipped_partial_rims: 0,
        healed_rims: 0,
        warnings: Vec::new(),
    };
    let status = close_holes_status(
        "scan",
        Some(&report),
        Some(12.5),
        false,
        &LocaleManager::for_tests(),
    );
    assert!(
        status.contains("\u{2068}12.5\u{2069} mm limit"),
        "status was {status:?}"
    );
}

#[test]
fn mesh_editor_close_holes_applies_the_rim_perimeter_limit() {
    let Some(mut scene) = scene_with_a_tube() else {
        panic!("the tube fixture must build; a test that returns here asserts nothing");
    };
    let before = scene.meshes()[0].mesh.indices().to_vec();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let entry = scene.meshes()[0].clone();
    assert!(edit_mode.begin_face_selection(&entry, &scene));
    assert!(edit_mode.select_all_faces());

    let result = apply_visible_selected_face_mesh_edit_action_with_limit(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CloseHoles,
        Some(1.0),
    );
    assert!(
        result.is_ok(),
        "close holes with a limit failed: {result:?}"
    );
    let Ok(outcome) = result else {
        panic!("close holes with a limit must return an outcome");
    };
    assert!(!outcome.apply.scene_changed);
    assert_eq!(scene.meshes()[0].mesh.indices(), before.as_slice());
    assert!(
        outcome
            .holes
            .iter()
            .any(|(_, report)| report.skipped_oversize_rims > 0),
        "a 1.0 mm rim limit must skip the oversize tube rims"
    );
}

fn scene_with_confirmed_meters_tube() -> Option<Scene> {
    let millimeters = scene_with_a_tube()?;
    let tube = &millimeters.meshes()[0].mesh;
    let in_meters = tube
        .vertices()
        .iter()
        .map(|vertex| Vertex {
            position: vertex.position.map(|value| value / 1000.0),
            ..*vertex
        })
        .collect();
    // As a glTF reader builds it.
    let meters = Mesh::new_in_unit(1000.0, None, in_meters, tube.indices().to_vec()).ok()?;
    let mut entry = SceneMesh::new(meters).with_import_units(UnitInterpretation::ambiguous_gltf());
    if !entry.confirm_import_units(SourceUnit::Meters) {
        return None;
    }
    let mut scene = Scene::new();
    scene.add(entry);
    Some(scene)
}

fn close_all_tube_rims(scene: &mut Scene, limit_mm: f32) -> (MeshEditReport, usize) {
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let entry = scene.meshes()[0].clone();
    assert!(edit_mode.begin_face_selection(&entry, scene));
    assert!(edit_mode.select_all_faces());
    let outcome = apply_visible_selected_face_mesh_edit_action_with_limit(
        scene,
        &mut edit_mode,
        LayerContextAction::CloseHoles,
        Some(limit_mm),
    )
    .expect("close holes must run");
    assert!(outcome.apply.scene_changed);
    let report = outcome
        .holes
        .into_iter()
        .find(|(layer_id, _)| *layer_id == entry.id())
        .expect("the edited layer must report its rims")
        .1;
    let boundary = boundary_edge_count(scene.meshes()[0].mesh.indices());
    (report, boundary)
}

#[test]
fn mesh_editor_close_holes_treats_confirmed_meters_like_millimeters() {
    let Some(mut millimeters) = scene_with_a_tube() else {
        panic!("the tube fixture must build; a test that returns here asserts nothing");
    };
    let Some(mut meters) = scene_with_confirmed_meters_tube() else {
        panic!("confirming meters must rescale the tube mesh");
    };

    // Top rim perimeter is 8 * 2 * 0.5 * sin(pi / 8) = 3.06 mm and bottom rim is
    // 8 * 2 * 4.0 * sin(pi / 8) = 24.49 mm, so a 10 mm cap closes only the top rim.
    let (mm_report, mm_boundary) = close_all_tube_rims(&mut millimeters, 10.0);
    let (meter_report, meter_boundary) = close_all_tube_rims(&mut meters, 10.0);

    assert_eq!(mm_report.filled_holes, 1);
    assert_eq!(mm_report.skipped_oversize_rims, 1);
    assert_eq!(mm_report.skipped_border_rims, 0);
    assert_eq!(mm_boundary, 8);
    assert_eq!(
        meter_report.filled_holes, 1,
        "confirmed meters close the same rim"
    );
    assert_eq!(
        meter_report.skipped_oversize_rims, 1,
        "confirmed meters skip the same oversize rim"
    );
    assert_eq!(meter_report.skipped_border_rims, 0);
    assert_eq!(meter_report.output_triangles, mm_report.output_triangles);
    assert_eq!(meter_boundary, mm_boundary);
}

#[test]
fn close_holes_limit_uses_layer_placement_scale() {
    let Some(mut scene) = scene_with_a_tube() else {
        panic!("the tube fixture must build; a test that returns here asserts nothing");
    };
    // The same millimeter tube, placed at one tenth its size: the world rims are
    // 0.1 * 24.49 mm = 2.449 mm and 0.1 * 3.06 mm = 0.306 mm.
    scene.meshes_mut()[0].transform = Affine3A::from_scale(Vec3::splat(0.1));
    let layer_id = scene.meshes()[0].id();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let entry = scene.meshes()[0].clone();
    assert!(edit_mode.begin_face_selection(&entry, &scene));
    assert!(edit_mode.select_all_faces());

    let outcome = apply_visible_selected_face_mesh_edit_action_with_limit(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CloseHoles,
        Some(1.0),
    )
    .expect("close holes must run");
    let report = outcome
        .holes
        .into_iter()
        .find(|(id, _)| *id == layer_id)
        .expect("the edited layer must report its rims")
        .1;

    assert_eq!(
        report.filled_holes, 1,
        "the 0.306 mm world rim is under the 1 mm cap and must close"
    );
    assert_eq!(
        report.skipped_oversize_rims, 1,
        "the 2.449 mm world rim exceeds the 1 mm cap and must stay open"
    );
}

#[test]
fn single_oversize_hole_status_uses_singular_form() {
    let report = MeshEditReport {
        input_vertices: 3,
        input_triangles: 1,
        output_vertices: 3,
        output_triangles: 1,
        removed_triangles: 0,
        filled_holes: 0,
        skipped_border_rims: 0,
        skipped_oversize_rims: 1,
        skipped_damaged_rims: 0,
        skipped_partial_rims: 0,
        healed_rims: 0,
        warnings: Vec::new(),
    };

    let status = close_holes_status(
        "scan",
        Some(&report),
        Some(12.5),
        false,
        &LocaleManager::for_tests(),
    );

    assert!(
        status.contains("hole over the"),
        "one oversize hole must select the catalog's [one] form, got {status:?}"
    );
}

#[test]
fn large_hundredth_limit_prints_two_decimals() {
    let report = MeshEditReport {
        input_vertices: 3,
        input_triangles: 1,
        output_vertices: 3,
        output_triangles: 1,
        removed_triangles: 0,
        filled_holes: 0,
        skipped_border_rims: 0,
        skipped_oversize_rims: 1,
        skipped_damaged_rims: 0,
        skipped_partial_rims: 0,
        healed_rims: 0,
        warnings: Vec::new(),
    };

    let status = close_holes_status(
        "scan",
        Some(&report),
        Some(99.99),
        false,
        &LocaleManager::for_tests(),
    );

    assert!(
        status.contains("\u{2068}99.99\u{2069} mm limit"),
        "99.99 is a hundredth and must print two decimals, got {status:?}"
    );
}

/// A close-holes batch that changes only the open tube must record its undo step
/// and status under the tube, not under the unchanged watertight layer before it.
#[test]
fn close_holes_undo_names_a_changed_layer() {
    let mut scene = scene_with_a_tube().expect("the tube fixture must build");
    let tetra = crate::app::layer_edits::tests::clean_tetrahedron().expect("the tetrahedron");
    assert_eq!(scene.insert(0, SceneMesh::new(tetra)), 0);
    let tube_id = scene.meshes()[1].id();
    let mut app = crate::app::OccluViewApp::new_for_tests(egui::Context::default());
    let mut context = app.active_context().expect("active scene");
    context.document.scene = Some(Arc::new(scene.clone()));
    for entry in scene.meshes().to_vec() {
        assert!(
            context
                .document
                .edit_mode
                .begin_face_selection(&entry, &scene)
        );
        assert!(context.document.edit_mode.select_all_faces());
    }

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut context.document.edit_mode,
        LayerContextAction::CloseHoles,
    )
    .expect("close holes must run");
    assert_eq!(outcome.changed_layers, vec![tube_id]);
    let expected = context
        .ui
        .locale
        .tr_with(crate::i18n::message_id!("undo-undid"), &[("layer", "tube")]);

    assert!(
        crate::app::layer_edits::apply_last_mesh_edit_undo_with_status(
            &mut context,
            &mut scene,
            &[]
        )
        .scene_changed
    );
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(expected.as_str())
    );
}

/// The tube as it arrives from a glTF file: its size is still a guess.
fn scene_with_a_tube_of_unknown_size() -> Scene {
    let mut scene = scene_with_a_tube().expect("the tube fixture must build");
    let entry = scene.meshes()[0]
        .clone()
        .with_import_units(UnitInterpretation::ambiguous_gltf());
    scene.meshes_mut()[0] = entry;
    scene
}

#[test]
fn layer_menu_close_holes_waits_for_confirmed_units() {
    let mut scene = scene_with_a_tube_of_unknown_size();
    let imported = Arc::clone(&scene.meshes()[0].mesh);
    let mut app = crate::app::OccluViewApp::new_for_tests(egui::Context::default());
    let mut context = app.active_context().expect("active scene");
    context.document.scene = Some(Arc::new(scene.clone()));
    let entry = scene.meshes()[0].clone();
    assert!(
        context
            .document
            .edit_mode
            .begin_face_selection(&entry, &scene)
    );
    assert!(context.document.edit_mode.select_all_faces());
    let close = request(&scene, 0, LayerContextAction::CloseHoles);

    let apply = apply_layer_mesh_edit_action_with_status(&mut context, &mut scene, &[], close);

    assert!(!apply.scene_changed);
    assert!(Arc::ptr_eq(&scene.meshes()[0].mesh, &imported));
    assert_eq!(context.document.edit_mode.undo_len(), 0);
    let status = context.scene_ui.status_message.clone().unwrap_or_default();
    assert!(status.starts_with("Set units first"), "{status}");
}

#[test]
fn mesh_editor_close_holes_waits_for_confirmed_units() {
    let mut scene = scene_with_a_tube_of_unknown_size();
    let imported = Arc::clone(&scene.meshes()[0].mesh);
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let entry = scene.meshes()[0].clone();
    assert!(edit_mode.begin_face_selection(&entry, &scene));
    assert!(edit_mode.select_all_faces());

    let refused = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CloseHoles,
    )
    .expect("close holes must answer");

    assert!(matches!(
        refused.refusal,
        Some(SelectionBatchRefusal::UnconfirmedUnits(_))
    ));
    assert!(Arc::ptr_eq(&scene.meshes()[0].mesh, &imported));
    assert_eq!(edit_mode.undo_len(), 0);
}
