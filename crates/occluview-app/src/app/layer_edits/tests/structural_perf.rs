//! Structural edit performance tests: connected-component selection timings on large grids.

#![expect(clippy::print_stdout, reason = "perf tests print timings")]

use std::time::{Duration, Instant};

use glam::Vec3;

use occluview_core::{Scene, ScenePickHit};
use occluview_mesh_edit::{FaceSelection, selected_connected_components_in_mesh};

use crate::edit_mode::EditModeController;
use crate::layer_actions::LayerContextAction;

use super::super::apply_visible_selected_face_mesh_edit_action_for_test;
use super::{explode_mesh_to_soup, grid_mesh, scene_with_mesh};

/// Select the even grid rows; returns `rows.div_ceil(2)` components.
fn even_row_strip_selection(cols: usize, rows: usize) -> (FaceSelection, usize) {
    let tris_per_row = 2 * cols;
    let mut mask = vec![false; tris_per_row * rows];
    let mut components = 0;
    for y in (0..rows).step_by(2) {
        for i in 0..tris_per_row {
            mask[y * tris_per_row + i] = true;
        }
        components += 1;
    }
    (FaceSelection::new(mask), components)
}

fn select_mask(scene: &Scene, edit_mode: &mut EditModeController, selection: &FaceSelection) {
    let layer_id = scene.meshes()[0].id();
    for (triangle_index, &selected) in selection.as_slice().iter().enumerate() {
        if selected {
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
}

fn separate_selected(scene: &mut Scene, edit_mode: &mut EditModeController) -> usize {
    let outcome = apply_visible_selected_face_mesh_edit_action_for_test(
        scene,
        edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    )
    .expect("separate ok");
    assert!(outcome.apply.scene_changed);
    scene.meshes().len()
}

/// Panics when a perf case takes 10 seconds or longer.
fn assert_perf_ceiling(elapsed: Duration, case: &str) {
    let ceiling = Duration::from_secs(10);
    assert!(
        elapsed < ceiling,
        "{case} took {elapsed:?}, past the {ceiling:?} regression ceiling"
    );
}

#[test]
#[ignore = "perf harness: run with --ignored --nocapture"]
fn perf_separate_fragmented_half() {
    let (cols, rows) = (300, 500); // 300k triangles
    let mesh = grid_mesh(cols, rows);
    let tri_count = mesh.triangle_count();
    let (selection, components) = even_row_strip_selection(cols, rows);
    let mut scene = scene_with_mesh(mesh);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_mask(&scene, &mut edit_mode, &selection);

    let start = Instant::now();
    let layers = separate_selected(&mut scene, &mut edit_mode);
    let elapsed = start.elapsed();

    println!(
        "SEPARATE {tri_count} tris, {components} components -> {layers} layers in {elapsed:?}"
    );
    assert_eq!(layers, components + 1);
    assert_perf_ceiling(elapsed, "perf_separate_fragmented_half");
}

#[test]
#[ignore = "perf harness: run with --ignored --nocapture"]
fn perf_label_1m() {
    let (cols, rows) = (1000, 500); // 1M triangles
    let mesh = grid_mesh(cols, rows);
    let (selection, components) = even_row_strip_selection(cols, rows);
    let start = Instant::now();
    let labelled = selected_connected_components_in_mesh(&mesh, &selection).expect("label");
    let elapsed = start.elapsed();
    let tris = mesh.triangle_count();
    let found = labelled.len();
    println!("LABEL {tris} tris -> {found} components (expected {components}) in {elapsed:?}");
    // A label per triangle would fail here, not just print a wrong number.
    assert_eq!(found, components);
    assert_perf_ceiling(elapsed, "perf_label_1m");
}

#[test]
#[ignore = "perf harness: run with --ignored --nocapture"]
fn perf_separate_soup_500k() {
    let (cols, rows) = (500, 500); // 500k triangles, 1.5M soup vertices
    let welded = grid_mesh(cols, rows);
    let soup = explode_mesh_to_soup(&welded);
    let tri_count = soup.triangle_count();
    let vtx_count = soup.vertices().len();
    let (selection, components) = even_row_strip_selection(cols, rows);
    let mut scene = scene_with_mesh(soup);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_mask(&scene, &mut edit_mode, &selection);

    let start = Instant::now();
    let layers = separate_selected(&mut scene, &mut edit_mode);
    let elapsed = start.elapsed();
    println!(
        "SEPARATE-SOUP-500K {tri_count} tris, {vtx_count} soup verts, \
         {components} selected strips -> {layers} layers in {elapsed:?}"
    );
    // One layer per selected strip plus the remainder, not one per triangle.
    assert_eq!(layers, components + 1);
    assert_perf_ceiling(elapsed, "perf_separate_soup_500k");
}

#[test]
#[ignore = "perf harness: run with --ignored --nocapture"]
fn perf_separate_1m() {
    let (cols, rows) = (1000, 500); // 1M triangles
    let mesh = grid_mesh(cols, rows);
    let tri_count = mesh.triangle_count();
    let (selection, components) = even_row_strip_selection(cols, rows);
    let mut scene = scene_with_mesh(mesh);
    let mut edit_mode = EditModeController::new(4, usize::MAX);
    select_mask(&scene, &mut edit_mode, &selection);

    let start = Instant::now();
    let layers = separate_selected(&mut scene, &mut edit_mode);
    let elapsed = start.elapsed();
    println!(
        "SEPARATE-1M {tri_count} tris, {components} components -> {layers} layers in {elapsed:?}"
    );
    assert_eq!(layers, components + 1);
    assert_perf_ceiling(elapsed, "perf_separate_1m");
}
