//! Layer repair tests: repair outcomes, warnings, and status messages.

use std::sync::Arc;

use occluview_core::{
    Mesh, MeshTexture, OverlayKind, Scene, SceneMesh, SourceUnit, UnitInterpretation,
};
use occluview_mesh_edit::{MeshEditWarning, RepairReport};

use crate::app::OccluViewApp;
use crate::edit_mode::{BusyFinish, EditModeCommand, EditModeController};
use crate::i18n::LocaleManager;
use crate::layer_actions::{LayerContextAction, LayerContextRequest};

use super::super::repair::{
    LayerRepairOutcome, apply_layer_repair_action, apply_layer_repair_action_with_status,
    clean_mesh_status, repaired_status,
};
use super::super::undo_redo::apply_layer_undo;
use super::commit_scene;
use super::{clean_tetrahedron, request, vertex};

/// A tetrahedron with one duplicated face, otherwise clean.
fn dirty_tetrahedron() -> Option<Mesh> {
    Mesh::new(
        Some("dirty tetra".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
            vertex(0.0, 0.0, 1.0),
        ],
        vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2, 0, 2, 1],
    )
    .ok()
}

#[test]
fn repair_layer_action_repairs_defects_and_records_single_undo() {
    let Some(mesh) = dirty_tetrahedron() else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[0].id();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let Some(token) = edit_mode.begin_layer_edit(&scene.meshes()[0], EditModeCommand::RepairMesh)
    else {
        panic!("required test setup or expected result was missing");
    };

    let repair_request = request(&scene, 0, LayerContextAction::RepairMesh);
    let outcome = apply_layer_repair_action(&mut scene, repair_request);
    assert!(
        matches!(outcome, Ok(LayerRepairOutcome::Repaired(_))),
        "duplicate-face tetrahedron must come back repaired"
    );
    let Ok(LayerRepairOutcome::Repaired(report)) = outcome else {
        panic!("required test setup or expected result was missing");
    };

    assert_eq!(report.removed_duplicate_triangles, 1);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4);
    assert_eq!(
        edit_mode.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert_eq!(edit_mode.undo_len(), 1);
    assert_eq!(edit_mode.undo_layer_id(), Some(layer_id));
}

#[test]
fn repair_layer_noop_pushes_no_undo_and_preserves_redo() {
    let (Some(dirty), Some(clean)) = (dirty_tetrahedron(), clean_tetrahedron()) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(dirty));
    scene.add(SceneMesh::new(clean));
    let dirty_layer_id = scene.meshes()[0].id();
    let mut edit_mode = EditModeController::new(4, 1_000_000);

    let Some(token) = edit_mode.begin_layer_edit(&scene.meshes()[0], EditModeCommand::RepairMesh)
    else {
        panic!("required test setup or expected result was missing");
    };
    let repair_request = request(&scene, 0, LayerContextAction::RepairMesh);
    let outcome = apply_layer_repair_action(&mut scene, repair_request);
    assert!(matches!(outcome, Ok(LayerRepairOutcome::Repaired(_))));
    let _ = edit_mode.finish_layer_edit_success(token);
    let undo_request = request(&scene, 0, LayerContextAction::UndoLastMeshEdit);
    let undo = apply_layer_undo(&mut scene, undo_request, &mut edit_mode);
    assert!(undo.scene_changed);
    assert_eq!(edit_mode.undo_len(), 0);
    assert_eq!(edit_mode.redo_layer_id(), Some(dirty_layer_id));

    let Some(token) = edit_mode.begin_layer_edit(&scene.meshes()[1], EditModeCommand::RepairMesh)
    else {
        panic!("required test setup or expected result was missing");
    };
    let noop_request = request(&scene, 1, LayerContextAction::RepairMesh);
    let outcome = apply_layer_repair_action(&mut scene, noop_request);
    assert!(
        matches!(outcome, Ok(LayerRepairOutcome::Clean(_))),
        "clean tetrahedron must come back untouched"
    );
    let Ok(LayerRepairOutcome::Clean(report)) = outcome else {
        panic!("required test setup or expected result was missing");
    };
    assert!(!report.changed_content());
    assert_eq!(scene.meshes()[1].mesh.triangle_count(), 4);
    let _ = edit_mode.finish_edit_noop(token);
    assert_eq!(edit_mode.undo_len(), 0);
    assert_eq!(edit_mode.redo_layer_id(), Some(dirty_layer_id));
}

#[test]
fn repair_layer_action_ignores_stale_layer_identity_without_mutating_scene() {
    let Some(mesh) = dirty_tetrahedron() else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let stale_layer_id = SceneMesh::new(Mesh::empty()).id();

    let outcome = apply_layer_repair_action(
        &mut scene,
        LayerContextRequest {
            index: 0,
            layer_id: stale_layer_id,
            action: LayerContextAction::RepairMesh,
        },
    );

    assert!(matches!(outcome, Ok(LayerRepairOutcome::Stale)));
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 5);
}

#[test]
fn repair_layer_action_drops_vertex_indexed_overlay() {
    let Some(mesh) = dirty_tetrahedron() else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let vertex_count = scene.meshes()[0].mesh.vertices().len();
    let colors = Arc::new(vec![[4u8, 5, 6, 255]; vertex_count]);
    scene.meshes_mut()[0] = scene.meshes()[0]
        .clone()
        .with_overlay(OverlayKind::Paint, Some(colors));
    let repair_request = request(&scene, 0, LayerContextAction::RepairMesh);

    let outcome = apply_layer_repair_action(&mut scene, repair_request);

    assert!(matches!(outcome, Ok(LayerRepairOutcome::Repaired(_))));
    assert_eq!(
        scene.meshes()[0].overlay_kind(),
        None,
        "repairing the mesh must drop its vertex-indexed overlay"
    );
}

#[test]
fn repair_status_lines_report_only_what_happened() {
    let clean = RepairReport::default();
    assert_eq!(
        clean_mesh_status("scan.stl", &clean, &LocaleManager::for_tests()),
        "Mesh is already clean: \u{2068}scan.stl\u{2069}"
    );

    let with_rims = RepairReport {
        open_rims_left: 2,
        ..RepairReport::default()
    };
    // Nested placeables produce nested isolation marks.
    assert_eq!(
        clean_mesh_status("scan.stl", &with_rims, &LocaleManager::for_tests()),
        "Mesh is already clean: \u{2068}scan.stl\u{2069}, \u{2068}\u{2068}2\u{2069} open rims left\u{2069}"
    );
    let one_rim = RepairReport {
        open_rims_left: 1,
        ..RepairReport::default()
    };
    assert_eq!(
        clean_mesh_status("scan.stl", &one_rim, &LocaleManager::for_tests()),
        "Mesh is already clean: \u{2068}scan.stl\u{2069}, \u{2068}\u{2068}1\u{2069} open rim left\u{2069}"
    );

    // Only non-zero counts appear, in pipeline order, with Fluent bidi isolation marks.
    let multi = RepairReport {
        welded_vertices: 1240,
        removed_degenerate_triangles: 86,
        removed_duplicate_triangles: 12,
        split_nonmanifold_edges: 3,
        split_bowtie_vertices: 2,
        reoriented_triangles: 154,
        removed_debris_components: 4,
        filled_holes: 12,
        warnings: vec![MeshEditWarning::DegenerateGeometry],
        ..RepairReport::default()
    };
    assert_eq!(
        repaired_status("scan.stl", &multi, &LocaleManager::for_tests()),
        "Repaired \u{2068}scan.stl\u{2069}: \u{2068}welded \u{2068}1240\u{2069} vertices, removed \u{2068}86\u{2069} slivers, \u{2068}12\u{2069} duplicate faces, \
         fixed \u{2068}3\u{2069} non-manifold edges, split \u{2068}2\u{2069} bowties, reoriented \u{2068}154\u{2069} triangles, \
         dropped \u{2068}4\u{2069} debris parts, closed \u{2068}12\u{2069} pinholes, \u{2068}1\u{2069} rim skipped (non-simple)\u{2069}"
    );

    let single = RepairReport {
        welded_vertices: 1,
        filled_holes: 1,
        ..RepairReport::default()
    };
    assert_eq!(
        repaired_status("scan.stl", &single, &LocaleManager::for_tests()),
        "Repaired \u{2068}scan.stl\u{2069}: \u{2068}welded \u{2068}1\u{2069} vertex, closed \u{2068}1\u{2069} pinhole\u{2069}"
    );
}

#[test]
fn repair_status_lists_flipped_components_and_unused_vertices() {
    let report = RepairReport {
        flipped_components: 3,
        removed_unreferenced_vertices: 7,
        ..RepairReport::default()
    };
    assert_eq!(
        repaired_status("scan.stl", &report, &LocaleManager::for_tests()),
        "Repaired \u{2068}scan.stl\u{2069}: \u{2068}flipped \u{2068}3\u{2069} inside-out parts, removed \u{2068}7\u{2069} unused vertices\u{2069}"
    );
}

#[test]
fn repair_stale_index_resolves_without_touching_undo() {
    let Some(mut scene) = commit_scene() else {
        panic!("commit fixture builds");
    };
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));
    let Some(token) = context
        .document
        .edit_mode
        .begin_layer_edit(&scene.meshes()[0], EditModeCommand::RepairMesh)
    else {
        panic!("the layer edit starts");
    };
    let _ = context.document.edit_mode.finish_layer_edit_success(token);
    assert_eq!(context.document.edit_mode.undo_len(), 1);
    let stale_request = LayerContextRequest {
        index: 7,
        layer_id: scene.meshes()[0].id(),
        action: LayerContextAction::RepairMesh,
    };
    let outcome = apply_layer_repair_action(&mut scene, stale_request);
    assert!(
        matches!(outcome, Ok(LayerRepairOutcome::Stale)),
        "a missing entry must resolve stale, never as an edit"
    );
    let apply = apply_layer_repair_action_with_status(&mut context, &mut scene, &[], stale_request);
    assert!(!apply.scene_changed);
    assert_eq!(context.document.edit_mode.undo_len(), 1);
    assert!(!context.document.has_unsaved_mesh_edits());
}

#[test]
fn repair_layer_request_records_one_undo_marks_unsaved_and_sets_repaired_status() {
    let Some(mesh) = dirty_tetrahedron() else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[0].id();
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));
    let request = request(&scene, 0, LayerContextAction::RepairMesh);

    let apply = apply_layer_repair_action_with_status(&mut context, &mut scene, &[], request);

    assert!(apply.scene_changed);
    assert!(apply.structural_scene_change);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4);
    assert!(context.document.unsaved_edit_layer_ids.contains(&layer_id));
    assert_eq!(context.document.edit_mode.undo_len(), 1);
    assert_eq!(context.document.edit_mode.undo_layer_id(), Some(layer_id));
    assert_eq!(context.document.edit_mode.redo_layer_id(), None);
    assert!(!context.document.edit_mode.is_busy());
    let Some(status) = context.scene_ui.status_message.as_deref() else {
        panic!("a repaired layer must set the status");
    };
    assert!(
        status.starts_with("Repaired "),
        "unexpected status {status:?}"
    );
}

/// A clean tetrahedron whose A-B seam uses duplicated vertices shifted by 2e-5 mm.
fn split_seam_tetrahedron(unit_scale: f32) -> Option<Mesh> {
    let edge = 100.0 * unit_scale;
    let gap = 2.0e-5 * unit_scale;
    Mesh::new(
        Some("split seam tetra".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(edge, 0.0, 0.0),
            vertex(0.0, edge, 0.0),
            vertex(0.0, 0.0, edge),
            vertex(gap, 0.0, 0.0),
            vertex(edge + gap, 0.0, 0.0),
        ],
        vec![4, 2, 5, 4, 5, 3, 1, 2, 3, 0, 3, 2],
    )
    .ok()
}

fn repair_one_layer(entry: SceneMesh) -> (RepairReport, usize) {
    let mut scene = Scene::new();
    scene.add(entry);
    let repair_request = request(&scene, 0, LayerContextAction::RepairMesh);
    let outcome = apply_layer_repair_action(&mut scene, repair_request).expect("repair must run");
    let LayerRepairOutcome::Repaired(report) = outcome else {
        panic!("the split seam tetrahedron must be repaired");
    };
    let triangles = scene.meshes()[0].mesh.triangle_count();
    (report, triangles)
}

#[test]
fn repair_welds_a_seam_in_millimeters_after_confirming_meters() {
    let Some(millimeter_mesh) = split_seam_tetrahedron(1.0) else {
        panic!("the millimeter fixture must build");
    };
    let Some(meter_mesh) = split_seam_tetrahedron(0.001) else {
        panic!("the meter fixture must build");
    };
    let mut entry =
        SceneMesh::new(meter_mesh).with_import_units(UnitInterpretation::ambiguous_gltf());
    assert!(
        entry.confirm_import_units(SourceUnit::Meters),
        "fixture: meters confirmation must rescale the mesh"
    );

    // The 2e-5 mm seam is inside the default 1e-4 mm weld step but outside a
    // 1e-7 mm step produced by dividing the epsilon by a stale meter scale.
    // The confirmed layer itself goes in, with the unit record a repair could misuse.
    let (mm_report, mm_triangles) = repair_one_layer(SceneMesh::new(millimeter_mesh));
    let (meter_report, meter_triangles) = repair_one_layer(entry);

    assert_eq!(mm_report.input_vertices, 6);
    assert_eq!(mm_report.welded_vertices, 2);
    assert_eq!(mm_report.output_vertices, 4);
    assert_eq!(mm_report.output_triangles, 4);
    assert_eq!(mm_report.filled_holes, 0);
    assert_eq!(mm_triangles, 4);
    assert_eq!(
        meter_report.welded_vertices, 2,
        "confirmed meters weld the same seam"
    );
    assert_eq!(meter_report.output_vertices, 4);
    assert_eq!(meter_report.output_triangles, 4);
    assert_eq!(meter_report.filled_holes, 0);
    assert_eq!(
        meter_report.removed_duplicate_triangles,
        mm_report.removed_duplicate_triangles
    );
    assert_eq!(
        meter_report.reoriented_triangles,
        mm_report.reoriented_triangles
    );
    assert_eq!(
        meter_report.removed_debris_components,
        mm_report.removed_debris_components
    );
    assert_eq!(meter_triangles, mm_triangles);
}

/// A 30 mm cone in meters whose tip is a flat with 0.02 mm edges.
fn blunt_cone_in_meters() -> Mesh {
    let (base, tip) = (0.03, 2.0e-5);
    Mesh::new(
        Some("blunt cone".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(base, 0.0, 0.0),
            vertex(0.0, base, 0.0),
            vertex(0.0, 0.0, base),
            vertex(tip, 0.0, base),
            vertex(0.0, tip, base),
        ],
        vec![
            0, 2, 1, 3, 4, 5, 0, 1, 4, 0, 4, 3, 0, 3, 5, 0, 5, 2, 1, 2, 5, 1, 5, 4,
        ],
    )
    .expect("fixture builds")
}

#[test]
fn repair_waits_for_confirmed_units() {
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(blunt_cone_in_meters())
            .with_import_units(UnitInterpretation::ambiguous_gltf()),
    );
    let imported = Arc::clone(&scene.meshes()[0].mesh);
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));
    let repair_request = request(&scene, 0, LayerContextAction::RepairMesh);

    // The weld step is 1e-4 mm; read as meters it would merge the 0.02 mm tip.
    let apply =
        apply_layer_repair_action_with_status(&mut context, &mut scene, &[], repair_request);

    assert!(!apply.scene_changed);
    assert!(
        Arc::ptr_eq(&scene.meshes()[0].mesh, &imported),
        "a mesh of unknown size went from {} to {} vertices",
        imported.vertices().len(),
        scene.meshes()[0].mesh.vertices().len()
    );
    assert!(!context.document.has_unsaved_mesh_edits());
    assert_eq!(context.document.edit_mode.undo_len(), 0);
    assert!(!context.document.edit_mode.is_busy());

    assert!(scene.meshes_mut()[0].confirm_import_units(SourceUnit::Meters));
    apply_layer_repair_action_with_status(&mut context, &mut scene, &[], repair_request);
    assert_eq!(
        scene.meshes()[0].mesh.vertices().len(),
        6,
        "in millimeters the tip is far wider than the weld step"
    );
}

/// A domed 20 mm sheet of 100 x 100 quads, two triangles each, textured from an atlas of
/// three charts: 9 x 9 quads, 5 x 5 quads, and the rest. Seam vertices repeat per chart.
fn atlas_scan() -> Mesh {
    let chart_of = |x: u16, y: u16| match (x, y) {
        (20..29, 20..29) => 1_u16,
        (60..65, 60..65) => 2,
        _ => 0,
    };
    let mut corners = std::collections::HashMap::new();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for y in 0..100 {
        for x in 0..100 {
            let chart = chart_of(x, y);
            let mut corner = |x: u16, y: u16| {
                *corners.entry((x, y, chart)).or_insert_with(|| {
                    let (px, py) = (f32::from(x) * 0.2, f32::from(y) * 0.2);
                    let mut at = vertex(px, py, (px * (20.0 - px) + py * (20.0 - py)) * 0.02);
                    at.uv = [(f32::from(chart) + px / 20.0) / 3.0, py / 20.0];
                    vertices.push(at);
                    u32::try_from(vertices.len() - 1).expect("fixture size")
                })
            };
            let quad = [
                corner(x, y),
                corner(x + 1, y),
                corner(x + 1, y + 1),
                corner(x, y + 1),
            ];
            indices.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]]);
        }
    }
    let mut mesh = Mesh::new(Some("atlas scan".into()), vertices, indices).expect("fixture builds");
    mesh.set_texture(MeshTexture::new(1, 1, vec![200, 150, 120, 255]));
    mesh
}

#[test]
fn repair_keeps_every_chart_of_a_textured_scan() {
    let source = atlas_scan();
    // 101 x 101 grid points, plus the 36 and 20 seam points the small charts repeat.
    assert_eq!(source.vertices().len(), 10_201 + 36 + 20);
    assert_eq!(source.triangle_count(), 20_000);
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(source.clone()));
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let mut context = app.active_context().expect("active scene");
    context.document.scene = Some(Arc::new(scene.clone()));
    let request = request(&scene, 0, LayerContextAction::RepairMesh);

    apply_layer_repair_action_with_status(&mut context, &mut scene, &[], request);

    let repaired = &scene.meshes()[0].mesh;
    assert_eq!(
        (repaired.triangle_count(), repaired.vertices().len()),
        (20_000, 10_257),
        "status: {:?}",
        context.scene_ui.status_message
    );
    assert_eq!(repaired.indices(), source.indices());
    assert_eq!(repaired.vertices(), source.vertices());
    assert!(!context.document.has_unsaved_mesh_edits());
}
