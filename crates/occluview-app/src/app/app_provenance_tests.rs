#![expect(clippy::expect_used)]

use std::sync::Arc;

use eframe::egui;
use occluview_core::{Mesh, Scene, SceneMesh, Vertex};
use occluview_formats::write::MeshWriteFormat;

use crate::app::app_layer_edits;
use crate::app::app_test_support::{named_scene, push_named_layer, scene_names, test_app};
use crate::app::layer_export::{
    automatic_export_format, default_layer_export_directory, default_layer_export_stem,
};
use crate::app::layers_overlay::LayerOverlayChanges;
use crate::app::OccluViewApp;
use crate::edit_mode::EditModeCommand;
use crate::layer_actions::{LayerContextAction, LayerContextRequest};

fn layer_ids(app: &OccluViewApp) -> Vec<occluview_core::SceneMeshId> {
    app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .map(SceneMesh::id)
        .collect()
}

#[test]
#[expect(clippy::too_many_lines, reason = "One fixture drives split, undo, redo and the export defaults.")]
fn split_then_undo_redo_keeps_source_paths_and_export_defaults() {
    let mut app = test_app("provenance-history");
    let cases = std::env::temp_dir().join(format!("occluview-provenance-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&cases);
    let source_file = cases.join("lower.stl");
    app.workspace.scenes[0].document.scene = Some(Arc::new(named_scene("lower", 0.0)));
    app.workspace.scenes[0].document.current_paths = vec![source_file.clone()];
    let source_id = layer_ids(&app)[0];

    let document = &mut app.workspace.scenes[0].document;
    let scene = document.scene.clone().expect("scene");
    let token = document
        .edit_mode
        .begin_scene_edit(
            scene.as_ref(),
            source_id,
            EditModeCommand::CutSelectionToNewLayer,
        )
        .expect("scene edit token");
    let mut draft = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    let derived = SceneMesh::new(
        Mesh::new(
            Some("derived".to_string()),
            vec![
                Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0)),
                Vertex::at(glam::Vec3::new(1.0, 0.0, 0.0)),
                Vertex::at(glam::Vec3::new(0.0, 1.0, 0.0)),
            ],
            vec![0, 1, 2],
        )
        .expect("test mesh"),
    )
    .with_source_layer_id(source_id);
    let derived_id = derived.id();
    draft.insert(1, derived);
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .finish_scene_edit_success(token, &draft),
        crate::edit_mode::BusyFinish::Applied
    );
    let previous = app.workspace.scenes[0].document.scene.clone();
    app.active_context()
        .expect("live test scene")
        .commit_structural_scene(previous.as_deref(), draft, &egui::Context::default());
    app.workspace.scenes[0]
        .document
        .mark_mesh_edits_unsaved(source_id);
    app.workspace.scenes[0]
        .document
        .mark_mesh_edits_unsaved(derived_id);

    let after_split = app.workspace.scenes[0].document.current_paths.clone();
    assert_eq!(
        after_split,
        vec![source_file.clone(), source_file.clone()],
        "a derived layer inherits the source path"
    );

    app.active_context()
        .expect("live test scene")
        .apply_history_navigation_now(false, &egui::Context::default());
    assert_eq!(
        scene_names(&app),
        vec!["lower".to_string()],
        "undo removes the derived layer"
    );
    assert_eq!(
        app.workspace.scenes[0].document.current_paths.len(),
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()
            .len(),
        "paths stay index-aligned with the scene"
    );
    assert_eq!(
        app.workspace.scenes[0].document.current_paths[0],
        source_file
    );

    app.active_context()
        .expect("live test scene")
        .apply_history_navigation_now(true, &egui::Context::default());
    assert_eq!(
        scene_names(&app),
        vec!["lower".to_string(), "derived".to_string()],
        "redo restores the derived layer"
    );
    let redone_paths = app.workspace.scenes[0].document.current_paths.clone();
    assert_eq!(
        redone_paths.len(),
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()
            .len()
    );
    assert_eq!(
        redone_paths,
        vec![source_file.clone(), source_file.clone()],
        "redo restores the inherited source path for the derived layer"
    );

    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    for index in 0..scene.meshes().len() {
        let directory = default_layer_export_directory(&redone_paths, index, None);
        assert_eq!(
            directory,
            Some(cases.clone()),
            "layer {index} should default to the folder it came from"
        );
        assert_eq!(
            default_layer_export_stem(&redone_paths, scene, index, MeshWriteFormat::StlBinary),
            "lower",
            "layer {index} should default to the source file's name"
        );
        assert_eq!(
            automatic_export_format(&redone_paths, index, &scene.meshes()[index].mesh),
            MeshWriteFormat::StlBinary,
            "layer {index} should keep the source file's format"
        );
    }
}

#[test]
fn removing_a_layer_keeps_the_survivor_path_aligned() {
    let mut app = test_app("provenance-remove");
    let mut scene = named_scene("lower", 0.0);
    let upper_id = push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let cases =
        std::env::temp_dir().join(format!("occluview-provenance-rm-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&cases);
    let lower_file = cases.join("lower.stl");
    let upper_file = cases.join("upper.stl");
    app.workspace.scenes[0].document.current_paths = vec![lower_file.clone(), upper_file.clone()];

    let mut draft = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    let removed = draft.remove(0);
    assert!(removed.is_some(), "the first layer is the one removed");
    let previous = app.workspace.scenes[0].document.scene.clone();
    app.active_context()
        .expect("live test scene")
        .commit_structural_scene(previous.as_deref(), draft, &egui::Context::default());

    assert_eq!(scene_names(&app), vec!["upper".to_string()]);
    assert_eq!(
        app.workspace.scenes[0].document.current_paths,
        vec![upper_file.clone()],
        "the survivor keeps its own path after a neighbour is removed"
    );

    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    assert_eq!(scene.meshes()[0].id(), upper_id);
    assert_eq!(
        default_layer_export_stem(
            &app.workspace.scenes[0].document.current_paths,
            scene,
            0,
            MeshWriteFormat::StlBinary
        ),
        "upper",
        "the survivor exports under its own name, not the removed layer's"
    );
    assert_eq!(
        default_layer_export_directory(&app.workspace.scenes[0].document.current_paths, 0, None),
        Some(cases),
        "and into its own folder"
    );
}

fn add_grid_layer(scene: &mut Scene, name: &str, x_offset: f32) {
    let mut other = grid_scene(name);
    let mut entry = other.remove(0).expect("the grid scene holds one layer");
    entry.transform = glam::Affine3A::from_translation(glam::Vec3::new(x_offset, 0.0, 0.0));
    scene.add(entry);
}

// Grid coordinates stay below 2^24.
#[expect(clippy::cast_precision_loss)]
fn grid_scene(name: &str) -> Scene {
    let cols = 4;
    let rows = 4;
    let mut vertices = Vec::new();
    for y in 0..=rows {
        for x in 0..=cols {
            vertices.push(Vertex::at(glam::Vec3::new(x as f32, y as f32, 0.0)));
        }
    }
    let stride = cols + 1;
    let mut indices = Vec::new();
    for y in 0..rows {
        for x in 0..cols {
            let a = u32::try_from(y * stride + x).expect("grid index fits u32");
            let b = a + 1;
            let c = a + u32::try_from(stride).expect("stride fits u32");
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    let mesh = Mesh::new(Some(name.to_string()), vertices, indices).expect("grid mesh");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    scene
}

fn cut_one_triangle(app: &mut OccluViewApp, index: usize) {
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .clone();
    let entry = scene.meshes()[index].clone();
    let layer_id = entry.id();
    let total = entry.mesh.triangle_count();
    assert!(
        total >= 8,
        "a whole-mesh selection is refused by design, and the part must be \
         large enough to cut again, so the source needs several triangles"
    );
    assert!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_face_selection(&entry, scene.as_ref()),
        "the edit session must open"
    );
    let marked = total / 4;
    for triangle_index in 0..marked {
        assert!(
            app.workspace.scenes[0].document.edit_mode.select_face_hit(
                scene.as_ref(),
                occluview_core::ScenePickHit {
                    layer_index: index,
                    layer_id,
                    triangle_index,
                    point: glam::Vec3::ZERO,
                    distance: 1.0,
                },
            ),
            "face {triangle_index} must be markable"
        );
    }
    let mut draft = scene.as_ref().clone();
    let apply = app_layer_edits::apply_visible_selected_face_mesh_edit_action_for_test(
        &mut draft,
        &mut app.workspace.scenes[0].document.edit_mode,
        LayerContextAction::CutSelectionToNewLayer,
    )
    .expect("cut ok");
    assert!(apply.apply.scene_changed, "the cut must change the scene");
    let ids_before: Vec<_> = scene.meshes().iter().map(SceneMesh::id).collect();
    for id in draft
        .meshes()
        .iter()
        .map(SceneMesh::id)
        .filter(|id| !ids_before.contains(id))
    {
        app.workspace.scenes[0].document.mark_mesh_edits_unsaved(id);
    }
    let previous = app.workspace.scenes[0].document.scene.clone();
    app.active_context()
        .expect("live test scene")
        .commit_structural_scene(previous.as_deref(), draft, &egui::Context::default());
}

fn remove_layer(app: &mut OccluViewApp, index: usize) {
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .clone();
    let layer_id = scene.meshes()[index].id();
    let paths = app.workspace.scenes[0].document.current_paths.clone();
    app.active_context()
        .expect("live test scene")
        .apply_layer_overlay_changes(
            scene,
            &paths,
            LayerOverlayChanges {
                context_request: Some(LayerContextRequest {
                    index,
                    layer_id,
                    action: LayerContextAction::Remove,
                }),
                layer_edits: Vec::new(),
                ..Default::default()
            },
            &egui::Context::default(),
        );
}

#[test]
fn a_second_generation_part_keeps_its_ancestor_file() {
    let mut app = test_app("provenance-generations");
    let cases = std::env::temp_dir().join(format!("occluview-gen-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&cases);
    let lower_file = cases.join("lower.stl");
    let bite_file = cases.join("bite.obj");
    let mut scene = grid_scene("lower");
    add_grid_layer(&mut scene, "bite", 20.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].document.current_paths = vec![lower_file.clone(), bite_file.clone()];

    cut_one_triangle(&mut app, 0);
    assert_eq!(
        scene_names(&app),
        vec!["lower".to_string(), "lower".to_string(), "bite".to_string()],
        "the cut inserts the part right after its source"
    );
    assert_eq!(
        app.workspace.scenes[0].document.current_paths[1], lower_file,
        "the first-generation part inherits its source file"
    );

    remove_layer(&mut app, 0);
    assert_eq!(
        app.workspace.scenes[0].document.current_paths,
        vec![lower_file.clone(), bite_file.clone()],
        "the part keeps the inherited path after its source is removed"
    );

    cut_one_triangle(&mut app, 0);

    remove_layer(&mut app, 0);

    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    let paths = app.workspace.scenes[0].document.current_paths.clone();
    assert_eq!(paths.len(), scene.meshes().len(), "paths stay aligned");
    assert_eq!(
        scene_names(&app),
        vec!["lower".to_string(), "bite".to_string()],
        "what remains is generation 2 and the unrelated scan"
    );
    assert_eq!(
        default_layer_export_directory(&paths, 0, None),
        Some(cases.clone()),
        "a second-generation part must still be offered its ancestor's folder"
    );
    assert_eq!(
        default_layer_export_stem(&paths, scene, 0, MeshWriteFormat::StlBinary),
        "lower",
        "and its ancestor's file name, not the neighbouring scan's"
    );
    assert_eq!(
        automatic_export_format(&paths, 0, &scene.meshes()[0].mesh),
        MeshWriteFormat::StlBinary,
        "and its ancestor's format"
    );
}

fn apply_face_action(app: &mut OccluViewApp, index: usize, action: LayerContextAction) {
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .clone();
    let entry = scene.meshes()[index].clone();
    let total = entry.mesh.triangle_count();
    assert!(total >= 8, "the source needs faces to cut");
    assert!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_face_selection(&entry, scene.as_ref()),
        "the edit session must open"
    );
    for triangle_index in 0..(total / 4) {
        assert!(
            app.workspace.scenes[0].document.edit_mode.select_face_hit(
                scene.as_ref(),
                occluview_core::ScenePickHit {
                    layer_index: index,
                    layer_id: entry.id(),
                    triangle_index,
                    point: glam::Vec3::ZERO,
                    distance: 1.0,
                },
            ),
            "face {triangle_index} must be markable"
        );
    }
    let mut draft = scene.as_ref().clone();
    let apply = app_layer_edits::apply_visible_selected_face_mesh_edit_action_for_test(
        &mut draft,
        &mut app.workspace.scenes[0].document.edit_mode,
        action,
    )
    .expect("action ok");
    assert!(
        apply.apply.scene_changed,
        "the action must change the scene"
    );
    let ids_before: Vec<_> = scene.meshes().iter().map(SceneMesh::id).collect();
    for id in draft
        .meshes()
        .iter()
        .map(SceneMesh::id)
        .filter(|id| !ids_before.contains(id))
    {
        app.workspace.scenes[0].document.mark_mesh_edits_unsaved(id);
    }
    let previous = app.workspace.scenes[0].document.scene.clone();
    app.active_context()
        .expect("live test scene")
        .commit_structural_scene(previous.as_deref(), draft, &egui::Context::default());
}

#[test]
fn cut_and_separate_parts_inherit_their_source_file_everywhere() {
    let cases = std::env::temp_dir().join(format!("occluview-inherit-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&cases);
    let source_file = cases.join("scan.stl");

    for action in [
        LayerContextAction::CutSelectionToNewLayer,
        LayerContextAction::SeparateSelectedComponents,
    ] {
        let mut app = test_app("provenance-inherit");
        let mut scene = grid_scene("scan");
        add_grid_layer(&mut scene, "other", 20.0);
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
        app.workspace.scenes[0].document.current_paths =
            vec![source_file.clone(), cases.join("other.obj")];

        apply_face_action(&mut app, 0, action);

        let scene = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene");
        let paths = app.workspace.scenes[0].document.current_paths.clone();
        assert!(
            paths.len() > 2,
            "{action:?} must have spawned at least one layer"
        );
        assert_eq!(paths.len(), scene.meshes().len(), "paths stay aligned");
        let other_ids: Vec<_> = scene
            .meshes()
            .iter()
            .filter(|entry| entry.mesh.name() != Some("scan"))
            .map(SceneMesh::id)
            .collect();
        let mut checked = 0;
        for index in 0..scene.meshes().len() {
            if other_ids.contains(&scene.meshes()[index].id()) {
                continue;
            }
            if index == 0 {
                continue; // the source layer itself
            }
            assert_eq!(
                default_layer_export_stem(&paths, scene, index, MeshWriteFormat::StlBinary),
                "scan",
                "layer {index} after {action:?} must inherit the source name"
            );
            checked += 1;
        }
        assert!(checked > 0, "{action:?} must have spawned a layer to check");
    }
}
