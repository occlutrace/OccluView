#![allow(clippy::expect_used, clippy::print_stdout)]

use super::super::{cut_separate::apply_separate_selected_components, SelectedFaceEditContext};
use super::{explode_mesh_to_soup, grid_mesh, scene_with_mesh};
use crate::edit_mode::{EditModeCommand, EditModeController};
use occluview_core::Scene;
use occluview_mesh_edit::FaceSelection;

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

pub(super) fn separate_directly(
    scene: &mut Scene,
    selection: &FaceSelection,
    edit_mode: &mut EditModeController,
) -> usize {
    let layer_id = scene.meshes()[0].id();
    let token = edit_mode
        .begin_scene_edit(scene, layer_id, EditModeCommand::SeparateSelectedComponents)
        .expect("scene edit token");
    let context = SelectedFaceEditContext {
        index: 0,
        layer_id,
        token,
    };
    apply_separate_selected_components(scene, context, selection, edit_mode).expect("separate ok");
    scene.meshes().len()
}

/// Upper bound for a manual perf run; `#[ignore]` keeps it out of the normal test run.
fn assert_perf_ceiling(elapsed: std::time::Duration, case: &str) {
    let ceiling = std::time::Duration::from_secs(10);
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

    let start = std::time::Instant::now();
    let layers = separate_directly(&mut scene, &selection, &mut edit_mode);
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
    let start = std::time::Instant::now();
    let labelled = occluview_mesh_edit::selected_connected_components_in_mesh(&mesh, &selection)
        .expect("label");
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

    let start = std::time::Instant::now();
    let layers = separate_directly(&mut scene, &selection, &mut edit_mode);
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

    let start = std::time::Instant::now();
    let layers = separate_directly(&mut scene, &selection, &mut edit_mode);
    let elapsed = start.elapsed();
    println!(
        "SEPARATE-1M {tri_count} tris, {components} components -> {layers} layers in {elapsed:?}"
    );
    assert_eq!(layers, components + 1);
    assert_perf_ceiling(elapsed, "perf_separate_1m");
}
