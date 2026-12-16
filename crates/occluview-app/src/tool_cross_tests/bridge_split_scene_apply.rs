//! Tests for applying Bridge Split previews to the scene and history.

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, OverlayKind, Scene, SceneMesh, UnitInterpretation, Vertex};
use occluview_mesh_edit::{BridgeSplitReport, CoreBridgeSplitResult};

use crate::bridge_split::scene_apply::{BridgeSplitSceneApplyError, BridgeSplitSceneResult};
use crate::bridge_split::{BridgeSplitTarget, apply_preview_to_scene};
use crate::edit_mode::{BusyFinish, EditModeCommand, EditModeController, StructuralHistoryStep};

fn mesh(name: &str, z: f32) -> Option<Mesh> {
    Mesh::new(
        Some(name.to_string()),
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, z)),
            Vertex::at(Vec3::new(1.0, 0.0, z)),
            Vertex::at(Vec3::new(0.0, 1.0, z)),
        ],
        vec![0, 1, 2],
    )
    .ok()
}

fn split_result() -> Option<CoreBridgeSplitResult> {
    Some(CoreBridgeSplitResult {
        part_a: mesh("Bridge - Part A", 0.0)?,
        part_b: mesh("Bridge - Part B", 1.0)?,
        report: BridgeSplitReport::default(),
    })
}

fn presentation_split_fixture() -> Option<(Scene, usize, CoreBridgeSplitResult)> {
    let other = mesh("Other", -1.0)?;
    let bridge = mesh("Bridge", 0.0)?;
    let tail = mesh("Tail", 2.0)?;
    let result = split_result()?;
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(other));
    let source_index = scene.add(
        SceneMesh::new(bridge)
            .with_import_units(UnitInterpretation::ambiguous_gltf())
            .with_transform(Affine3A::from_translation(Vec3::new(3.0, 4.0, 5.0)))
            .with_tint([0.2, 0.4, 0.6, 1.0])
            .with_opacity(0.45)
            .with_wireframe(true)
            .with_show_vertex_colors(false),
    );
    scene.meshes_mut()[source_index].show_orientation = true;
    scene.meshes_mut()[source_index].show_texture = true;
    scene.add(SceneMesh::new(tail));
    Some((scene, source_index, result))
}

fn assert_presentation_matches_source(part: &SceneMesh, source: &SceneMesh) {
    assert_eq!(part.import_units(), source.import_units());
    assert_eq!(part.import_bbox(), source.import_bbox());
    assert_eq!(
        part.export_source_layer_id(),
        source.export_source_layer_id()
    );
    assert_eq!(part.transform, source.transform);
    assert!(
        part.tint
            .into_iter()
            .zip(source.tint)
            .all(|(left, right)| left.to_bits() == right.to_bits())
    );
    assert_eq!(part.opacity.to_bits(), source.opacity.to_bits());
    assert_eq!(part.visible, source.visible);
    assert_eq!(part.wireframe, source.wireframe);
    assert_eq!(part.show_orientation, source.show_orientation);
    assert_eq!(part.show_vertex_colors, source.show_vertex_colors);
    assert_eq!(part.show_texture, source.show_texture);
}

#[test]
fn scene_apply_replaces_source_and_inserts_presentation_matched_part_b() {
    let Some((scene, source_index, result)) = presentation_split_fixture() else {
        panic!("required test setup or expected result was missing");
    };
    let source = scene.meshes()[source_index].clone();
    let target = BridgeSplitTarget::capture(&source);
    let outcome: Result<BridgeSplitSceneResult, BridgeSplitSceneApplyError> =
        apply_preview_to_scene(&scene, target, &result);
    assert!(outcome.is_ok(), "valid preview should apply");
    let Ok(applied) = outcome else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(applied.source_layer_id, source.id());
    assert_eq!(applied.scene.meshes().len(), 4);
    let part_a = &applied.scene.meshes()[source_index];
    let part_b = &applied.scene.meshes()[source_index + 1];
    assert_eq!(part_a.id(), source.id());
    assert_ne!(part_b.id(), source.id());
    assert_eq!(part_b.id(), applied.part_b_layer_id);
    assert_eq!(part_a.mesh.name(), Some("Bridge - Part A"));
    assert_eq!(part_b.mesh.name(), Some("Bridge - Part B"));
    for part in [part_a, part_b] {
        assert_presentation_matches_source(part, &source);
    }
    assert_eq!(
        applied.scene.meshes()[source_index + 2].mesh.name(),
        Some("Tail")
    );
}

#[test]
fn scene_apply_rejects_a_stale_or_hidden_target() {
    let Some(bridge) = mesh("Bridge", 0.0) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(result) = split_result() else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(bridge));
    let target = BridgeSplitTarget::capture(&scene.meshes()[index]);

    scene.meshes_mut()[index].transform = Affine3A::from_translation(Vec3::X);
    assert!(matches!(
        apply_preview_to_scene(&scene, target, &result),
        Err(BridgeSplitSceneApplyError::TargetChanged)
    ));

    scene.meshes_mut()[index].transform = Affine3A::IDENTITY;
    scene.meshes_mut()[index].visible = false;
    assert!(matches!(
        apply_preview_to_scene(&scene, target, &result),
        Err(BridgeSplitSceneApplyError::TargetUnavailable)
    ));
}

#[test]
fn scene_apply_rejects_position_edits_with_unchanged_topology() {
    let Some(bridge) = mesh("Bridge", 0.0) else {
        panic!("missing bridge fixture");
    };
    let Some(result) = split_result() else {
        panic!("missing preview fixture");
    };
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(bridge));
    let original = scene.meshes()[index].mesh.clone();
    let target = BridgeSplitTarget::capture(&scene.meshes()[index]);
    let mut vertices = original.vertices().to_vec();
    vertices[0].position[2] += 0.5;
    let Some(sculpted) = original.with_sculpted_vertices(vertices) else {
        panic!("position-only edit must preserve vertex count");
    };
    assert_eq!(sculpted.topology_id(), original.topology_id());
    assert_ne!(sculpted.geometry_id(), original.geometry_id());
    scene.meshes_mut()[index].mesh = std::sync::Arc::new(sculpted);

    assert!(matches!(
        apply_preview_to_scene(&scene, target, &result),
        Err(BridgeSplitSceneApplyError::TargetChanged)
    ));
}

#[test]
fn scene_apply_rejects_a_preview_with_an_empty_part() {
    let Some(bridge) = mesh("Bridge", 0.0) else {
        panic!("missing bridge fixture");
    };
    let Some(result) = split_result() else {
        panic!("missing preview fixture");
    };
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(bridge));
    let target = BridgeSplitTarget::capture(&scene.meshes()[index]);
    let empty_a = CoreBridgeSplitResult {
        part_a: Mesh::empty(),
        part_b: result.part_b.clone(),
        report: BridgeSplitReport::default(),
    };
    let empty_b = CoreBridgeSplitResult {
        part_a: result.part_a.clone(),
        part_b: Mesh::empty(),
        report: BridgeSplitReport::default(),
    };

    for preview in [&empty_a, &empty_b] {
        assert!(
            matches!(
                apply_preview_to_scene(&scene, target, preview),
                Err(BridgeSplitSceneApplyError::InvalidPreview)
            ),
            "a preview with an empty part must be rejected"
        );
    }
    assert_eq!(scene.meshes().len(), 1, "the input scene must be unchanged");
}

#[test]
fn bridge_split_undo_restores_the_exact_pre_split_scene_without_part_b() {
    let Some(bridge) = mesh("Bridge", 0.0) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(tail) = mesh("Tail", 2.0) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(result) = split_result() else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let source_index = scene.add(SceneMesh::new(bridge));
    scene.add(SceneMesh::new(tail));
    let original = scene.clone();
    let source = scene.meshes()[source_index].clone();
    let target = BridgeSplitTarget::capture(&source);
    let mut edit_mode = EditModeController::new(8, 10_000_000);

    let Some(token) = edit_mode.begin_scene_edit(&scene, source.id(), EditModeCommand::BridgeSplit)
    else {
        panic!("required test setup or expected result was missing");
    };
    let Ok(applied) = apply_preview_to_scene(&scene, target, &result) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        edit_mode.finish_scene_edit_success(token, &applied.scene),
        BusyFinish::Applied
    );

    let step = edit_mode.undo_last_scene_edit(&applied.scene, source.id());
    assert!(matches!(step, StructuralHistoryStep::Restored(_)));
    let StructuralHistoryStep::Restored(restored) = step else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(restored.meshes().len(), original.meshes().len());
    for (restored_entry, original_entry) in restored.meshes().iter().zip(original.meshes()) {
        assert_eq!(restored_entry.id(), original_entry.id());
        assert_eq!(
            restored_entry.mesh.topology_id(),
            original_entry.mesh.topology_id()
        );
        assert_eq!(
            restored_entry.mesh.geometry_id(),
            original_entry.mesh.geometry_id()
        );
        assert_eq!(restored_entry.transform, original_entry.transform);
    }
}

#[test]
fn both_split_parts_are_immediately_valid_mesh_editor_targets() {
    let Some(bridge) = mesh("Bridge", 0.0) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(result) = split_result() else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let source_index = scene.add(SceneMesh::new(bridge));
    let target = BridgeSplitTarget::capture(&scene.meshes()[source_index]);
    let Ok(applied) = apply_preview_to_scene(&scene, target, &result) else {
        panic!("required test setup or expected result was missing");
    };
    let part_a = applied.scene.meshes()[source_index].clone();
    let part_b = applied.scene.meshes()[source_index + 1].clone();
    let mut editor = EditModeController::new(8, 10_000_000);

    assert!(editor.begin_face_selection(&part_a, &applied.scene));
    assert_eq!(editor.selected_layer_id(), Some(part_a.id()));
    assert!(editor.begin_face_selection(&part_b, &applied.scene));
    assert_eq!(editor.selected_layer_id(), Some(part_b.id()));
    assert!(editor.begin_face_selection(&part_a, &applied.scene));
    assert_eq!(editor.selected_layer_id(), Some(part_a.id()));
}

#[test]
fn scene_apply_rejects_a_point_cloud_target() {
    let Some(result) = split_result() else {
        panic!("missing preview fixture");
    };
    let cloud = Mesh::point_cloud(
        Some("Scan points".to_string()),
        vec![Vertex::at(Vec3::new(0.0, 0.0, 0.0))],
    );
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(cloud));
    let target = BridgeSplitTarget::capture(&scene.meshes()[index]);

    assert!(matches!(
        apply_preview_to_scene(&scene, target, &result),
        Err(BridgeSplitSceneApplyError::TargetUnavailable)
    ));
    assert_eq!(scene.meshes().len(), 1);
}

#[test]
fn scene_apply_rejects_a_target_layer_that_is_gone() {
    let Some(bridge) = mesh("Bridge", 0.0) else {
        panic!("missing bridge fixture");
    };
    let Some(result) = split_result() else {
        panic!("missing preview fixture");
    };
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(bridge));
    let target = BridgeSplitTarget::capture(&scene.meshes()[index]);
    assert!(scene.remove(index).is_some());

    assert!(matches!(
        apply_preview_to_scene(&scene, target, &result),
        Err(BridgeSplitSceneApplyError::TargetUnavailable)
    ));
}

#[test]
fn scene_apply_drops_a_target_layer_overlay_that_indexes_old_vertices() {
    let Some(bridge) = mesh("Bridge", 0.0) else {
        panic!("missing bridge fixture");
    };
    let Some(result) = split_result() else {
        panic!("missing preview fixture");
    };
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(bridge).with_overlay(
        OverlayKind::Paint,
        Some(std::sync::Arc::new(vec![[1u8, 2, 3, 255]; 3])),
    ));
    let target = BridgeSplitTarget::capture(&scene.meshes()[index]);

    let Ok(applied) = apply_preview_to_scene(&scene, target, &result) else {
        panic!("valid preview should apply");
    };
    assert!(
        applied.scene.meshes()[index].overlay_kind().is_none(),
        "replacing the mesh must drop the vertex-indexed overlay"
    );
}
