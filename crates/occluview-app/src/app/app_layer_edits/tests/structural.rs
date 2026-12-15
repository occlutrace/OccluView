//! Structural-op tests: Separate, Cut, Delete and Crop, and the component cap.
#![expect(
    clippy::expect_used,
    clippy::float_cmp,
    reason = "tests expect valid fixtures and compare exact grid coordinates and tint arrays"
)]

use glam::Vec3;

use occluview_core::{Mesh, MeshTexture, Scene, ScenePickHit, Vertex};
use occluview_mesh_edit::FaceSelection;

use crate::edit_mode::{EditModeCommand, EditModeController};
use crate::layer_actions::LayerContextAction;

use super::super::cut_separate::{
    apply_separate_selected_components, split_selection_into_meshes, MAX_SEPARATE_COMPONENTS,
};
use super::super::selection_ops::apply_selection_action;
use super::super::SelectedFaceEditContext;
use super::{explode_mesh_to_soup, grid_mesh, request, scene_with_mesh, separate_directly};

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

    let request = request(&scene, 0, LayerContextAction::SeparateSelectedComponents);
    let apply = apply_selection_action(&mut scene, request, &mut edit_mode)
        .expect("separate ok");
    assert!(apply.scene_changed && apply.structural_scene_change);
    assert_eq!(scene.meshes().len(), 3);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4);
    assert_eq!(scene.meshes()[1].mesh.triangle_count(), 2);
    assert_eq!(scene.meshes()[2].mesh.triangle_count(), 2);
    assert_eq!(scene.meshes()[1].mesh.bbox().min.x, 0.0);
    assert_eq!(scene.meshes()[2].mesh.bbox().min.x, 3.0);
}

#[test]
#[expect(clippy::cast_possible_truncation)]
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

    let request = request(&scene, 0, LayerContextAction::SeparateSelectedComponents);
    let apply = apply_selection_action(&mut scene, request, &mut edit_mode)
        .expect("separate ok");
    assert!(apply.scene_changed);
    let component = &scene.meshes()[1].mesh;
    assert_eq!(component.triangle_count(), 2);
    let mut actual: Vec<[u8; 4]> = component
        .vertices()
        .iter()
        .map(|vertex| vertex.color)
        .collect();
    actual.sort_unstable();
    assert_eq!(actual, expected, "component vertices keep the source colors");
}

/// `n` pairwise-disconnected triangles, so a full selection has `n` components.
#[expect(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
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
    let mut scene = scene_with_mesh(isolated_triangles_mesh(count));
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    let selection = FaceSelection::new(vec![true; count]);
    let layer_id = scene.meshes()[0].id();
    let token = edit_mode
        .begin_scene_edit(
            &scene,
            layer_id,
            EditModeCommand::SeparateSelectedComponents,
        )
        .expect("scene edit token");
    let context = SelectedFaceEditContext {
        index: 0,
        layer_id,
        token,
    };

    let apply = apply_separate_selected_components(&mut scene, context, &selection, &mut edit_mode)
        .expect("cap refusal must not error");
    assert!(!apply.scene_changed, "capped Separate must be a no-op");
    assert_eq!(scene.meshes().len(), 1, "no new layers were spawned");
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), count);
    assert_eq!(edit_mode.undo_layer_id(), None);
    assert_eq!(edit_mode.undo_len(), 0);
    assert!(!edit_mode.is_busy());
}

#[test]
fn separate_at_cap_still_runs() {
    let count = MAX_SEPARATE_COMPONENTS;
    let mut scene = scene_with_mesh(isolated_triangles_mesh(count + 1));
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    let mut mask = vec![true; count + 1];
    mask[count] = false; // last triangle stays with the source
    let selection = FaceSelection::new(mask);
    let layer_id = scene.meshes()[0].id();
    let token = edit_mode
        .begin_scene_edit(
            &scene,
            layer_id,
            EditModeCommand::SeparateSelectedComponents,
        )
        .expect("scene edit token");
    let context = SelectedFaceEditContext {
        index: 0,
        layer_id,
        token,
    };
    let apply = apply_separate_selected_components(&mut scene, context, &selection, &mut edit_mode)
        .expect("separate at cap ok");
    assert!(apply.scene_changed);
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

    let request = request(&scene, 0, LayerContextAction::DeleteSelectedFaces);
    let apply = apply_selection_action(&mut scene, request, &mut edit_mode)
        .expect("delete ok");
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

    let request = request(&scene, 0, LayerContextAction::CropToSelectedFaces);
    let apply =
        apply_selection_action(&mut scene, request, &mut edit_mode).expect("crop ok");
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

    let request = request(&scene, 0, LayerContextAction::CutSelectionToNewLayer);
    let apply =
        apply_selection_action(&mut scene, request, &mut edit_mode).expect("cut ok");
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

    let request = request(&scene, 0, LayerContextAction::SeparateSelectedComponents);
    let apply = apply_selection_action(&mut scene, request, &mut edit_mode)
        .expect("separate ok");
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

    let request = request(&scene, 0, LayerContextAction::SeparateSelectedComponents);
    let apply = apply_selection_action(&mut scene, request, &mut edit_mode)
        .expect("separate ok");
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

    let request = request(&scene, 0, LayerContextAction::SeparateSelectedComponents);
    let apply = apply_selection_action(&mut scene, request, &mut edit_mode)
        .expect("separate ok");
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
    let mut mask = vec![false; mesh.triangle_count()];
    for row in [0, 2] {
        let start = row * tris_per_row;
        for slot in mask.iter_mut().skip(start).take(tris_per_row) {
            *slot = true;
        }
    }
    let selection = FaceSelection::new(mask);
    let mut scene = scene_with_mesh(mesh);
    let source_tint = scene.meshes()[0].tint;
    let mut edit_mode = EditModeController::new(4, usize::MAX);

    let layers = separate_directly(&mut scene, &selection, &mut edit_mode);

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
            assert_ne!(part.tint, other.tint, "spawned parts must have distinct tints");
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
    let mut mesh = grid_mesh(2, 1);
    let vertices: Vec<Vertex> = mesh
        .vertices()
        .iter()
        .map(|vertex| {
            let mut vertex = *vertex;
            vertex.uv = [0.5, 0.5];
            vertex
        })
        .collect();
    let mut textured = Mesh::new(Some("grid".into()), vertices, mesh.indices().to_vec())
        .expect("grid with uvs");
    textured.set_texture(MeshTexture::new(1, 1, vec![10, 20, 30, 255]));
    let split = split_selection_into_meshes(&textured, &[vec![0]]).expect("split");
    assert!(split.components[0]
        .texture()
        .is_some_and(|texture| texture.rgba.as_slice() == [10, 20, 30, 255].as_slice()));
    assert!(split.remainder
        .texture()
        .is_some_and(|texture| texture.rgba.as_slice() == [10, 20, 30, 255].as_slice()));

    let mut plain = grid_mesh(2, 1);
    plain.set_texture(MeshTexture::new(1, 1, vec![10, 20, 30, 255]));
    let split = split_selection_into_meshes(&plain, &[vec![0]]).expect("split");
    assert!(split.components[0].texture().is_none());
    assert!(split.remainder.texture().is_none());
}
