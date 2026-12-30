//! Structural commit tests: scene installation, path reconciliation, and layer lineage.

#![allow(
    clippy::expect_used,
    reason = "Structural commit tests assert fixture setup and expected scene installation."
)]

use std::sync::Arc;

use glam::Vec3;
use occluview_core::{Mesh, SceneMesh, SourceUnit, UnitInterpretation, Vertex};

use super::*;
use crate::app::test_support::test_app;

fn vertex(x: f32, y: f32, z: f32) -> Vertex {
    Vertex::at(Vec3::new(x, y, z))
}

fn named_layer(name: &str) -> SceneMesh {
    let mesh = Mesh::new(
        Some(name.to_string()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
        ],
        vec![0, 1, 2],
    )
    .expect("the fixture's fixed triangle list is a valid mesh");
    SceneMesh::new(mesh)
}

fn scene_with_layers(layers: impl IntoIterator<Item = SceneMesh>) -> Scene {
    let mut scene = Scene::new();
    for layer in layers {
        scene.add(layer);
    }
    scene
}

#[test]
fn a_layer_restored_by_history_keeps_its_source_path() {
    let lower = named_layer("Lower");
    let upper = named_layer("Upper");
    let both = scene_with_layers([lower, upper.clone()]);
    let only_upper = scene_with_layers([upper]);
    let paths = vec![PathBuf::from("lower.stl"), PathBuf::from("upper.stl")];
    let mut app = test_app("departed-layer-path");
    let ctx = egui::Context::default();
    let mut context = app.active_context().expect("live test scene");
    context.document.scene = Some(Arc::new(both.clone()));
    context.document.current_paths.clone_from(&paths);

    context.commit_structural_scene(Some(&both), only_upper.clone(), &ctx);
    assert_eq!(context.document.current_paths, paths[1..]);

    context.commit_structural_scene(Some(&only_upper), both, &ctx);
    assert_eq!(context.document.current_paths, paths);
    assert!(context.document.departed_layer_paths.is_empty());
}

#[test]
fn a_structural_commit_drops_unsaved_edits_of_removed_layers() {
    let kept = named_layer("Kept");
    let removed = named_layer("Removed");
    let kept_id = kept.id();
    let removed_id = removed.id();
    let scene = scene_with_layers([kept.clone(), removed]);
    let draft = scene_with_layers([kept]);
    let mut app = test_app("unsaved-edit-retention");
    let ctx = egui::Context::default();
    let mut context = app.active_context().expect("live test scene");
    context.document.scene = Some(Arc::new(scene.clone()));
    context.document.current_paths = vec![PathBuf::new(); scene.meshes().len()];
    context
        .document
        .unsaved_edit_layer_ids
        .extend([kept_id, removed_id]);

    context.commit_structural_scene(Some(&scene), draft, &ctx);

    assert_eq!(
        context.document.unsaved_edit_layer_ids,
        BTreeSet::from([kept_id]),
        "a removed layer must not stay marked as an unsaved edit"
    );
}

#[test]
fn inserting_part_in_middle_preserves_retained_ids_and_gives_new_id_empty_path() {
    let lower = named_layer("Lower");
    let upper = named_layer("Upper");
    let prep = named_layer("Prep");
    let part_b = named_layer("Part B");
    let old_scene = scene_with_layers([lower.clone(), upper.clone(), prep.clone()]);
    let new_scene = scene_with_layers([lower, part_b, upper, prep]);
    let old_paths = vec![
        PathBuf::from("/cases/lower.stl"),
        PathBuf::from("/cases/upper.stl"),
        PathBuf::from("/cases/prep.stl"),
    ];

    let reconciled = reconcile_scene_paths(&old_scene, &old_paths, &new_scene);

    assert_eq!(
        reconciled,
        vec![
            PathBuf::from("/cases/lower.stl"),
            PathBuf::new(),
            PathBuf::from("/cases/upper.stl"),
            PathBuf::from("/cases/prep.stl"),
        ]
    );
}

#[test]
fn removing_and_reordering_layers_maps_paths_by_stable_id() {
    let lower = named_layer("Lower");
    let upper = named_layer("Upper");
    let prep = named_layer("Prep");
    let old_scene = scene_with_layers([lower.clone(), upper, prep.clone()]);
    let new_scene = scene_with_layers([prep, lower]);
    let old_paths = vec![
        PathBuf::from("/cases/lower.stl"),
        PathBuf::from("/cases/upper.stl"),
        PathBuf::from("/cases/prep.stl"),
    ];

    let reconciled = reconcile_scene_paths(&old_scene, &old_paths, &new_scene);

    assert_eq!(
        reconciled,
        vec![
            PathBuf::from("/cases/prep.stl"),
            PathBuf::from("/cases/lower.stl"),
        ]
    );
}

#[test]
fn structural_undo_and_redo_share_the_same_reconciliation_helper() {
    let lower = named_layer("Lower");
    let split_part = named_layer("Split Part");
    let baseline = scene_with_layers([lower.clone()]);
    let split = scene_with_layers([lower, split_part]);
    let baseline_paths = vec![PathBuf::from("/cases/lower.stl")];

    let redo_paths = reconcile_scene_paths(&baseline, &baseline_paths, &split);
    let undo_paths = reconcile_scene_paths(&split, &redo_paths, &baseline);
    let redo_again_paths = reconcile_scene_paths(&baseline, &undo_paths, &split);

    assert_eq!(
        redo_paths,
        vec![PathBuf::from("/cases/lower.stl"), PathBuf::new()]
    );
    assert_eq!(undo_paths, vec![PathBuf::from("/cases/lower.stl")]);
    assert_eq!(redo_again_paths, redo_paths);
}

#[test]
fn derived_layer_keeps_the_source_export_path() {
    let source = named_layer("Source");
    let derived = named_layer("Source part").with_source_layer_id(source.id());
    let old_scene = scene_with_layers([source.clone()]);
    let new_scene = scene_with_layers([source, derived]);
    let old_paths = vec![PathBuf::from("/cases/source.stl")];

    assert_eq!(
        reconcile_scene_paths(&old_scene, &old_paths, &new_scene),
        vec![
            PathBuf::from("/cases/source.stl"),
            PathBuf::from("/cases/source.stl"),
        ]
    );
}

#[test]
fn an_empty_slot_falls_through_to_the_lineage_root() {
    let source = named_layer("Source");
    let derived = named_layer("Source part").with_source_layer_id(source.id());
    let old_scene = scene_with_layers([source]);
    let new_scene = scene_with_layers([derived]);
    let old_paths = vec![PathBuf::from("/cases/source.stl")];

    assert_eq!(
        reconcile_scene_paths(&old_scene, &old_paths, &new_scene),
        vec![PathBuf::from("/cases/source.stl")],
        "the part must reach its ancestor's file through the origin map"
    );
}

#[test]
fn a_layer_without_any_lineage_file_stays_empty() {
    let generated = named_layer("Generated");
    let old_scene = scene_with_layers([]);
    let new_scene = scene_with_layers([generated]);

    assert_eq!(
        reconcile_scene_paths(&old_scene, &[], &new_scene),
        vec![PathBuf::new()],
        "a layer without a source file must not borrow another layer's file"
    );
}

#[test]
fn committing_an_empty_draft_clears_the_scene_and_its_paths() {
    let layer = named_layer("Lower");
    let layer_id = layer.id();
    let scene = scene_with_layers([layer]);
    let mut app = test_app("empty-structural-commit");
    let ctx = egui::Context::default();
    let mut context = app.active_context().expect("live test scene");
    context.document.scene = Some(Arc::new(scene.clone()));
    context.document.current_paths = vec![PathBuf::from("/cases/lower.stl")];
    context
        .document
        .departed_layer_paths
        .insert(layer_id, PathBuf::from("/cases/removed.stl"));

    context.commit_structural_scene(Some(&scene), Scene::new(), &ctx);

    assert!(
        context.document.scene.is_none(),
        "an empty draft must clear the live scene"
    );
    assert!(
        context.document.current_paths.is_empty(),
        "the recorded paths must leave with the scene"
    );
    assert!(
        context.document.departed_layer_paths.is_empty(),
        "a cleared scene must keep no path for a removed layer"
    );
}

#[test]
fn a_structural_commit_without_a_previous_scene_starts_with_blank_paths() {
    let layer = named_layer("Lower");
    let scene = scene_with_layers([layer]);
    let mut app = test_app("first-structural-commit");
    let ctx = egui::Context::default();
    let mut context = app.active_context().expect("live test scene");
    context.document.current_paths = vec![PathBuf::from("/cases/stale.stl")];

    context.commit_structural_scene(None, scene, &ctx);

    assert_eq!(
        context.document.current_paths,
        vec![PathBuf::new()],
        "a first commit has no previous layer files to inherit"
    );
    assert!(
        context.document.scene.is_some(),
        "the draft becomes the live scene"
    );
}

#[test]
fn a_unit_change_reframes_the_camera_both_ways() {
    let before = named_layer("Arch").with_import_units(UnitInterpretation::ambiguous_gltf());
    let mut after = before.clone();
    assert!(after.confirm_import_units(SourceUnit::Meters));
    let small = scene_with_layers([before]);
    let large = scene_with_layers([after]);
    let mut app = test_app("unit-change-framing");
    let ctx = egui::Context::default();
    let mut context = app.active_context().expect("live test scene");
    context.set_scene(small.clone(), true);
    let height = |context: &SceneContext<'_>| {
        context
            .render
            .camera
            .expect("framed scene")
            .orthographic_height
    };
    let opened = height(&context);

    context.commit_structural_scene(Some(&small), large.clone(), &ctx);
    assert!(height(&context) > opened * 100.0, "{}", height(&context));

    context.commit_structural_scene(Some(&large), small, &ctx);
    assert!((height(&context) - opened).abs() <= opened * 1e-3);
}
