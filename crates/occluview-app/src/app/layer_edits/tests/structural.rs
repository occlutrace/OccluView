//! Structural-op tests: Separate, Cut, Delete and Crop, and the component cap.
#![expect(
    clippy::float_cmp,
    reason = "tests compare exact grid coordinates and tint arrays"
)]

use glam::Vec3;

use occluview_core::{Mesh, MeshTexture, Scene, ScenePickHit, Vertex};

use crate::edit_mode::EditModeController;
use crate::layer_actions::LayerContextAction;

use super::super::apply_visible_selected_face_mesh_edit_action_for_test;
use super::super::cut_separate::{MAX_SEPARATE_COMPONENTS, split_selection_into_meshes};
use super::{explode_mesh_to_soup, grid_mesh, scene_with_mesh};

fn select_faces(scene: &Scene, edit_mode: &mut EditModeController, triangles: &[usize]) {
    let layer_id = scene.meshes()[0].id();
    for &triangle_index in triangles {
        assert!(edit_mode.select_face_hit_with_mode(
            scene,
            ScenePickHit {
                layer_index: 0,
                layer_id,
                triangle_index,
                point: Vec3::ZERO,
                distance: 1.0,
            },
            false,
        ));
    }
}

#[test]
fn separate_two_strips_yields_two_layers_and_deterministic_order() {
    let mesh = grid_mesh(4, 1);
    let mut scene = scene_with_mesh(mesh);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_faces(&scene, &mut edit_mode, &[0, 1, 6, 7]);

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    )
    .expect("separate ok");
    let apply = outcome.apply;
    assert!(apply.scene_changed && apply.structural_scene_change);
    assert_eq!(scene.meshes().len(), 3);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4);
    assert_eq!(scene.meshes()[1].mesh.triangle_count(), 2);
    assert_eq!(scene.meshes()[2].mesh.triangle_count(), 2);
    assert_eq!(scene.meshes()[1].mesh.bbox().min.x, 0.0);
    assert_eq!(scene.meshes()[2].mesh.bbox().min.x, 3.0);
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    reason = "Small grid indices are truncated intentionally into byte color channels."
)]
fn separate_preserves_vertex_attributes_on_components() {
    let mut mesh = grid_mesh(4, 1);
    let colored: Vec<Vertex> = mesh
        .vertices()
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let mut v = *v;
            v.color = [(i as u8).wrapping_mul(7), 1, 2, 255];
            v
        })
        .collect();
    mesh = Mesh::new(Some("grid".into()), colored, mesh.indices().to_vec()).expect("recolor");
    let mut expected: Vec<[u8; 4]> = mesh.indices()[..6]
        .iter()
        .map(|&index| mesh.vertices()[index as usize].color)
        .collect();
    expected.sort_unstable();
    expected.dedup();
    let mut scene = scene_with_mesh(mesh);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_faces(&scene, &mut edit_mode, &[0, 1]);

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    )
    .expect("separate ok");
    let apply = outcome.apply;
    assert!(apply.scene_changed);
    let component = &scene.meshes()[1].mesh;
    assert_eq!(component.triangle_count(), 2);
    let mut actual: Vec<[u8; 4]> = component
        .vertices()
        .iter()
        .map(|vertex| vertex.color)
        .collect();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "component vertices keep the source colors"
    );
}

/// `n` pairwise-disconnected triangles, so a full selection has `n` components.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "Small isolated-triangle fixtures fit exactly in f32 and u32."
)]
fn isolated_triangles_mesh(n: usize) -> Mesh {
    let mut vertices = Vec::with_capacity(n * 3);
    let mut indices = Vec::with_capacity(n * 3);
    for i in 0..n {
        let base = (i * 3) as u32;
        let x = i as f32 * 4.0;
        vertices.push(Vertex::at(Vec3::new(x, 0.0, 0.0)));
        vertices.push(Vertex::at(Vec3::new(x + 1.0, 0.0, 0.0)));
        vertices.push(Vertex::at(Vec3::new(x, 1.0, 0.0)));
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    Mesh::new(Some("islands".into()), vertices, indices).expect("valid islands mesh")
}

#[test]
fn separate_refuses_selection_that_explodes_past_the_cap() {
    let count = MAX_SEPARATE_COMPONENTS + 1;
    let mut scene = scene_with_mesh(isolated_triangles_mesh(count + 1));
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    let triangles: Vec<usize> = (0..count).collect();
    select_faces(&scene, &mut edit_mode, &triangles);

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    )
    .expect("cap refusal must not error");
    assert!(
        !outcome.apply.scene_changed,
        "capped Separate must be a no-op"
    );
    assert_eq!(scene.meshes().len(), 1, "no new layers were spawned");
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), count + 1);
    assert_eq!(edit_mode.undo_layer_id(), None);
    assert_eq!(edit_mode.undo_len(), 0);
    assert!(!edit_mode.is_busy());
}

#[test]
fn separate_at_cap_still_runs() {
    let count = MAX_SEPARATE_COMPONENTS;
    let mut scene = scene_with_mesh(isolated_triangles_mesh(count + 1));
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    let triangles: Vec<usize> = (0..count).collect();
    select_faces(&scene, &mut edit_mode, &triangles);
    let layer_id = scene.meshes()[0].id();
    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    )
    .expect("separate at cap ok");
    assert!(outcome.apply.scene_changed);
    assert_eq!(scene.meshes().len(), count + 1);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    assert_eq!(edit_mode.undo_len(), 1);
    assert_eq!(edit_mode.undo_layer_id(), Some(layer_id));
    assert!(!edit_mode.is_busy());
}

#[test]
fn delete_removes_only_selected_faces_and_keeps_a_clean_remainder() {
    let mesh = grid_mesh(3, 1);
    let mut scene = scene_with_mesh(mesh);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_faces(&scene, &mut edit_mode, &[2, 3]); // middle column

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::DeleteSelectedFaces,
    )
    .expect("delete ok");
    let apply = outcome.apply;
    assert!(apply.scene_changed);
    assert_eq!(scene.meshes().len(), 1, "delete never spawns layers");
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4);
}

#[test]
fn crop_keeps_exactly_the_selection() {
    let mesh = grid_mesh(3, 1);
    let mut scene = scene_with_mesh(mesh);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_faces(&scene, &mut edit_mode, &[0, 1]); // first column only

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CropToSelectedFaces,
    )
    .expect("crop ok");
    let apply = outcome.apply;
    assert!(apply.scene_changed);
    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(
        scene.meshes()[0].mesh.triangle_count(),
        2,
        "kept only the selection"
    );
}

#[test]
fn cut_moves_selection_to_a_new_layer_preserving_presentation() {
    let mesh = grid_mesh(3, 1);
    let mut scene = scene_with_mesh(mesh);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    let before_transform = scene.meshes()[0].transform;
    scene.meshes_mut()[0].show_orientation = true;
    select_faces(&scene, &mut edit_mode, &[0, 1]); // first column

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CutSelectionToNewLayer,
    )
    .expect("cut ok");
    let apply = outcome.apply;
    assert!(apply.scene_changed && apply.structural_scene_change);
    assert_eq!(scene.meshes().len(), 2);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4);
    assert_eq!(scene.meshes()[1].mesh.triangle_count(), 2);
    assert_eq!(scene.meshes()[1].transform, before_transform);
    assert!(scene.meshes()[1].show_orientation);
}

#[test]
fn separate_soup_connected_patch_is_one_part_not_confetti() {
    // As soup the patch shares no vertex index, so index topology alone sees
    // two islands; after the weld it is one.
    let soup = explode_mesh_to_soup(&grid_mesh(3, 1));
    let mut scene = scene_with_mesh(soup);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_faces(&scene, &mut edit_mode, &[0, 1]); // first column, one patch

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    )
    .expect("separate ok");
    let apply = outcome.apply;
    assert!(apply.scene_changed && apply.structural_scene_change);
    assert_eq!(
        scene.meshes().len(),
        2,
        "one connected soup patch -> remainder + one part (not one per triangle)"
    );
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4, "remainder");
    assert_eq!(scene.meshes()[1].mesh.triangle_count(), 2, "the patch");
}

#[test]
fn separate_soup_two_walls_become_two_parts_plus_one_remainder() {
    let soup = explode_mesh_to_soup(&grid_mesh(4, 1));
    let mut scene = scene_with_mesh(soup);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_faces(&scene, &mut edit_mode, &[0, 1, 6, 7]); // columns 0 and 3

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    )
    .expect("separate ok");
    let apply = outcome.apply;
    assert!(apply.scene_changed);
    assert_eq!(
        scene.meshes().len(),
        3,
        "two marked walls -> remainder + two parts"
    );
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4, "one remainder");
    assert_eq!(scene.meshes()[1].mesh.triangle_count(), 2);
    assert_eq!(scene.meshes()[2].mesh.triangle_count(), 2);
    let source_tint = scene.meshes()[0].tint;
    for part in scene.meshes().iter().skip(1) {
        assert_ne!(part.tint, source_tint);
    }
}

#[test]
fn separate_remainder_stays_one_layer_even_when_the_cut_disconnects_it() {
    let soup = explode_mesh_to_soup(&grid_mesh(3, 1));
    let mut scene = scene_with_mesh(soup);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_faces(&scene, &mut edit_mode, &[2, 3]); // middle column only

    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    )
    .expect("separate ok");
    let apply = outcome.apply;
    assert!(apply.scene_changed);
    assert_eq!(
        scene.meshes().len(),
        2,
        "one marked island + one (disconnected) remainder layer"
    );
    assert_eq!(
        scene.meshes()[0].mesh.triangle_count(),
        4,
        "remainder holds both disjoint columns in one layer"
    );
    assert_eq!(
        scene.meshes()[1].mesh.triangle_count(),
        2,
        "the marked column"
    );
}

#[test]
fn separate_parts_get_distinct_tints_so_the_split_is_visible() {
    let mesh = grid_mesh(4, 4);
    let tris_per_row = 2 * 4;
    let mut triangles = Vec::new();
    for row in [0, 2] {
        let start = row * tris_per_row;
        triangles.extend(start..start + tris_per_row);
    }
    let mut scene = scene_with_mesh(mesh);
    let source_tint = scene.meshes()[0].tint;
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_faces(&scene, &mut edit_mode, &triangles);

    apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    )
    .expect("separate ok");
    let layers = scene.meshes().len();

    assert!(layers >= 2, "separate must spawn at least one part layer");
    for part in scene.meshes().iter().skip(1) {
        assert_ne!(
            part.tint, source_tint,
            "a spawned part must not share the source tint (invisible split)"
        );
    }
    let parts: Vec<_> = scene.meshes().iter().skip(1).collect();
    assert_eq!(
        parts.len(),
        2,
        "two disconnected selected rows must produce two parts"
    );
    for (index, part) in parts.iter().enumerate() {
        for other in parts.iter().skip(index + 1) {
            assert_ne!(
                part.tint, other.tint,
                "spawned parts must have distinct tints"
            );
        }
    }
}

#[test]
fn partition_rejects_invalid_and_overlapping_components() {
    let source = grid_mesh(2, 1);
    for components in [
        vec![vec![source.triangle_count()]],
        vec![vec![0, 1], vec![1, 2]],
        vec![vec![0, 0]],
    ] {
        let result = split_selection_into_meshes(&source, &components);
        assert!(
            result.is_err(),
            "invalid partition must be refused before constructing layers"
        );
    }
    let split = split_selection_into_meshes(&source, &[vec![0], vec![1]])
        .expect("a disjoint partition is valid");
    assert_eq!(split.components.len(), 2);
    assert_eq!(split.remainder.triangle_count(), 2);
}

#[test]
fn separate_keeps_the_source_texture_only_on_parts_with_uvs() {
    let mesh = grid_mesh(2, 1);
    let vertices: Vec<Vertex> = mesh
        .vertices()
        .iter()
        .map(|vertex| {
            let mut vertex = *vertex;
            vertex.uv = [0.5, 0.5];
            vertex
        })
        .collect();
    let mut textured =
        Mesh::new(Some("grid".into()), vertices, mesh.indices().to_vec()).expect("grid with uvs");
    textured.set_texture(MeshTexture::new(1, 1, vec![10, 20, 30, 255]));
    let split = split_selection_into_meshes(&textured, &[vec![0]]).expect("split");
    assert!(
        split.components[0]
            .texture()
            .is_some_and(|texture| texture.rgba.as_slice() == [10, 20, 30, 255].as_slice())
    );
    assert!(
        split
            .remainder
            .texture()
            .is_some_and(|texture| texture.rgba.as_slice() == [10, 20, 30, 255].as_slice())
    );

    let mut plain = grid_mesh(2, 1);
    plain.set_texture(MeshTexture::new(1, 1, vec![10, 20, 30, 255]));
    let split = split_selection_into_meshes(&plain, &[vec![0]]).expect("split");
    assert!(split.components[0].texture().is_none());
    assert!(split.remainder.texture().is_none());
}
