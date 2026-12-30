//! Tests for screen-space polygon face selection and invalid outlines.

use eframe::egui;
use glam::Vec3;
use occluview_core::test_support::two_triangle_mesh;
use occluview_core::{Mesh, Scene, SceneMesh, Vertex};

use super::super::super::test_fixtures::{
    box_polygon, dense_lasso_fixture, grid_mesh, lasso_over_dense_mesh, ortho_camera,
    polygon_selected, viewport_rect,
};
use super::super::{FaceSelectionState, ScreenPolygonSelectionRequest};

#[test]
fn screen_polygon_selection_rejects_nonfinite_outlines_without_changing_marks() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        two_triangle_mesh(Some("invalid outline")).unwrap_or_else(|| panic!("valid fixture mesh")),
    ));
    let Some(mut selection) = FaceSelectionState::empty_for_layer(scene.meshes()[0].id(), 2) else {
        panic!("nonempty fixture selection");
    };
    selection.write_face(0, true);
    let before = selection.clone();
    let camera = ortho_camera();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for unmark in [false, true] {
            let mut polygon = box_polygon(egui::pos2(100.0, 100.0), egui::pos2(300.0, 300.0));
            polygon.push(egui::pos2(invalid, 200.0));
            assert_eq!(
                selection.select_screen_polygon(
                    &scene,
                    &camera,
                    ScreenPolygonSelectionRequest {
                        viewport_rect: viewport,
                        polygon_px: &polygon,
                        unmark,
                        through_mesh: true,
                    },
                ),
                None
            );
            assert_eq!(selection, before);
        }
    }
}

#[test]
fn screen_polygon_selection_rejects_outlines_that_are_short_or_degenerate() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        two_triangle_mesh(Some("invalid outline")).unwrap_or_else(|| panic!("valid fixture mesh")),
    ));
    let Some(mut selection) = FaceSelectionState::empty_for_layer(scene.meshes()[0].id(), 2) else {
        panic!("nonempty fixture selection");
    };
    selection.write_face(0, true);
    let before = selection.clone();
    let camera = ortho_camera();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let outlines = [
        Vec::new(),
        vec![egui::pos2(150.0, 150.0)],
        vec![egui::pos2(100.0, 100.0), egui::pos2(200.0, 100.0)],
        vec![
            egui::pos2(100.0, 100.0),
            egui::pos2(200.0, 100.0),
            egui::pos2(300.0, 100.0),
        ],
        vec![
            egui::pos2(500.0, 500.0),
            egui::pos2(600.0, 500.0),
            egui::pos2(600.0, 600.0),
        ],
    ];
    for polygon in &outlines {
        for unmark in [false, true] {
            assert_eq!(
                selection.select_screen_polygon(
                    &scene,
                    &camera,
                    ScreenPolygonSelectionRequest {
                        viewport_rect: viewport,
                        polygon_px: polygon,
                        unmark,
                        through_mesh: true,
                    },
                ),
                None
            );
            assert_eq!(selection, before);
        }
    }
}

#[test]
fn screen_polygon_selection_takes_faces_overlapping_outline_not_disjoint_ones() {
    let mesh = Mesh::new(
        Some("lasso".into()),
        vec![
            Vertex::at(Vec3::new(-1.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(1.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
            Vertex::at(Vec3::new(100.0, 100.0, 0.0)),
            Vertex::at(Vec3::new(101.0, 100.0, 0.0)),
            Vertex::at(Vec3::new(100.0, 101.0, 0.0)),
        ],
        vec![0, 1, 2, 3, 4, 5],
    );
    assert!(mesh.is_ok(), "mesh should construct");
    let Ok(mesh) = mesh else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let Some(mut selection) = FaceSelectionState::empty_for_layer(layer_id, 2) else {
        panic!("required test setup or expected result was missing");
    };
    let camera = ortho_camera();
    let viewport = viewport_rect();
    let polygon = box_polygon(egui::pos2(100.0, 100.0), egui::pos2(300.0, 300.0));

    let changed = selection.select_screen_polygon(
        &scene,
        &camera,
        ScreenPolygonSelectionRequest {
            viewport_rect: viewport,
            polygon_px: &polygon,
            unmark: false,
            through_mesh: false,
        },
    );

    assert_eq!(changed, Some(true));
    assert_eq!(selection.selected_faces, vec![true, false]);
}

#[test]
fn screen_polygon_selection_surface_mode_excludes_back_faces() {
    let mesh = Mesh::new(
        Some("facing".into()),
        vec![
            Vertex::at(Vec3::new(-1.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(1.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
            Vertex::at(Vec3::new(2.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(4.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(3.0, 1.0, 0.0)),
        ],
        // [3,5,4] reverses [3,4,5], so triangle 1 faces -z.
        vec![0, 1, 2, 3, 5, 4],
    );
    assert!(mesh.is_ok(), "mesh should construct");
    let Ok(mesh) = mesh else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let Some(mut surface) = FaceSelectionState::empty_for_layer(layer_id, 2) else {
        panic!("required test setup or expected result was missing");
    };
    let camera = ortho_camera();
    let viewport = viewport_rect();
    let polygon = box_polygon(egui::pos2(100.0, 100.0), egui::pos2(300.0, 300.0));

    surface
        .select_screen_polygon(
            &scene,
            &camera,
            ScreenPolygonSelectionRequest {
                viewport_rect: viewport,
                polygon_px: &polygon,
                unmark: false,
                through_mesh: false,
            },
        )
        .unwrap_or(false);
    assert_eq!(surface.selected_faces, vec![true, false]);

    let Some(mut through) = FaceSelectionState::empty_for_layer(layer_id, 2) else {
        panic!("required test setup or expected result was missing");
    };
    through
        .select_screen_polygon(
            &scene,
            &camera,
            ScreenPolygonSelectionRequest {
                viewport_rect: viewport,
                polygon_px: &polygon,
                unmark: false,
                through_mesh: true,
            },
        )
        .unwrap_or(false);
    assert_eq!(through.selected_faces, vec![true, true]);
}

#[test]
fn screen_polygon_selection_includes_visible_geometry_behind_the_orthographic_eye() {
    let grid = grid_mesh(2, 20.0, "behind-eye");
    let vertices = grid
        .vertices()
        .iter()
        .map(|vertex| {
            let p = Vec3::from_array(vertex.position);
            Vertex::at(Vec3::new(p.x, p.y, p.z + 150.0))
        })
        .collect();
    let mesh = Mesh::new(Some("behind-eye".into()), vertices, grid.indices().to_vec())
        .expect("valid fixture mesh");
    let camera = ortho_camera();
    let polygon = box_polygon(egui::pos2(5.0, 5.0), egui::pos2(395.0, 395.0));

    let (selected, total) = polygon_selected(mesh, &camera, &polygon, false);

    assert!(total > 0, "fixture must have faces");
    assert_eq!(
        selected, total,
        "geometry behind the orthographic eye is still visible to selection"
    );
}

#[test]
fn screen_polygon_selection_accumulates_and_shift_unmarks() {
    let mesh = Mesh::new(
        Some("two".into()),
        vec![
            Vertex::at(Vec3::new(-10.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(-8.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(-9.0, -8.0, 0.0)),
            Vertex::at(Vec3::new(10.0, 10.0, 0.0)),
            Vertex::at(Vec3::new(12.0, 10.0, 0.0)),
            Vertex::at(Vec3::new(11.0, 12.0, 0.0)),
        ],
        vec![0, 1, 2, 3, 4, 5],
    );
    assert!(mesh.is_ok(), "mesh should construct");
    let Ok(mesh) = mesh else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let Some(mut selection) = FaceSelectionState::empty_for_layer(layer_id, 2) else {
        panic!("required test setup or expected result was missing");
    };
    let camera = ortho_camera();
    let left = box_polygon(egui::pos2(110.0, 100.0), egui::pos2(195.0, 320.0));
    let right = box_polygon(egui::pos2(205.0, 100.0), egui::pos2(290.0, 320.0));

    assert_eq!(
        select_polygon(&mut selection, &scene, &camera, &left, false),
        Some(true)
    );
    assert_eq!(selection.selected_faces, vec![true, false]);

    assert_eq!(
        select_polygon(&mut selection, &scene, &camera, &right, false),
        Some(true)
    );
    assert_eq!(selection.selected_faces, vec![true, true]);

    assert_eq!(
        select_polygon(&mut selection, &scene, &camera, &right, true),
        Some(true)
    );
    assert_eq!(selection.selected_faces, vec![true, false]);

    assert_eq!(
        select_polygon(&mut selection, &scene, &camera, &right, true),
        Some(false)
    );
}

fn select_polygon(
    selection: &mut FaceSelectionState,
    scene: &Scene,
    camera: &occluview_core::Camera,
    polygon: &[egui::Pos2],
    unmark: bool,
) -> Option<bool> {
    selection.select_screen_polygon(
        scene,
        camera,
        ScreenPolygonSelectionRequest {
            viewport_rect: viewport_rect(),
            polygon_px: polygon,
            unmark,
            through_mesh: false,
        },
    )
}

#[test]
fn screen_polygon_marquee_selects_every_enclosed_face_on_dense_mesh() {
    let mesh = grid_mesh(8, 4.0, "grid");
    let triangle_count = mesh.triangle_count();
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let Some(mut selection) = FaceSelectionState::empty_for_layer(layer_id, triangle_count) else {
        panic!("required test setup or expected result was missing");
    };
    let camera = ortho_camera();
    let viewport = viewport_rect();
    let marquee = box_polygon(egui::pos2(50.0, 50.0), egui::pos2(350.0, 350.0));

    let changed = selection.select_screen_polygon(
        &scene,
        &camera,
        ScreenPolygonSelectionRequest {
            viewport_rect: viewport,
            polygon_px: &marquee,
            unmark: false,
            through_mesh: false,
        },
    );

    assert_eq!(changed, Some(true));
    assert_eq!(selection.selected_count(), triangle_count);
}

#[test]
fn micro_triangle_selects_in_surface_mode_when_zoomed() {
    // Degeneracy is judged at the facet's own scale.
    let micro = Mesh::new(
        Some("micro-tri".into()),
        vec![
            Vertex::at(Vec3::new(-0.0075, -0.0075, 0.0)),
            Vertex::at(Vec3::new(0.0075, -0.0075, 0.0)),
            Vertex::at(Vec3::new(0.0, 0.0075, 0.0)),
        ],
        vec![0, 1, 2],
    );
    assert!(micro.is_ok(), "micro mesh should construct");
    let Ok(micro) = micro else {
        panic!("required test setup or expected result was missing");
    };
    let mut camera = ortho_camera();
    camera.orthographic_height = 0.1;
    let lasso = box_polygon(egui::pos2(150.0, 150.0), egui::pos2(250.0, 250.0));
    let (sel, total) = polygon_selected(micro, &camera, &lasso, false);
    assert_eq!(total, 1);
    assert_eq!(
        sel, 1,
        "a camera-facing micro triangle must select in surface mode"
    );
}

#[test]
fn zero_area_triangle_still_skipped_in_surface_mode() {
    let sliver = Mesh::new(
        Some("zero-area".into()),
        vec![
            Vertex::at(Vec3::new(-10.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(10.0, 0.0, 0.0)),
        ],
        vec![0, 1, 2],
    );
    assert!(sliver.is_ok(), "collinear mesh should construct");
    let Ok(sliver) = sliver else {
        panic!("required test setup or expected result was missing");
    };
    let lasso = box_polygon(egui::pos2(100.0, 100.0), egui::pos2(300.0, 300.0));
    let (surface_sel, _) = polygon_selected(sliver.clone(), &ortho_camera(), &lasso, false);
    assert_eq!(surface_sel, 0, "zero-area triangle has no facing side");
    let (through_sel, _) = polygon_selected(sliver, &ortho_camera(), &lasso, true);
    assert_eq!(through_sel, 1, "through mode still takes what it touches");
}

#[test]
fn small_lasso_on_a_huge_flat_quad_marks_both_triangles() {
    let quad = Mesh::new(
        Some("flat-quad".into()),
        vec![
            Vertex::at(Vec3::new(-40.0, -40.0, 0.0)),
            Vertex::at(Vec3::new(40.0, -40.0, 0.0)),
            Vertex::at(Vec3::new(-40.0, 40.0, 0.0)),
            Vertex::at(Vec3::new(40.0, 40.0, 0.0)),
        ],
        vec![0, 1, 2, 1, 3, 2],
    );
    assert!(quad.is_ok(), "quad mesh should construct");
    let Ok(quad) = quad else {
        panic!("required test setup or expected result was missing");
    };
    let lasso = box_polygon(egui::pos2(180.0, 180.0), egui::pos2(220.0, 220.0));
    let (sel, total) = polygon_selected(quad, &ortho_camera(), &lasso, false);
    assert_eq!(total, 2, "quad is two triangles");
    assert_eq!(
        sel, 2,
        "a small lasso must mark the whole flat quad it sits on"
    );
}

#[test]
fn lasso_fully_inside_one_giant_triangle_marks_it() {
    let triangle = Mesh::new(
        Some("giant-tri".into()),
        vec![
            Vertex::at(Vec3::new(-45.0, -45.0, 0.0)),
            Vertex::at(Vec3::new(45.0, -45.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 45.0, 0.0)),
        ],
        vec![0, 1, 2],
    );
    assert!(triangle.is_ok(), "triangle mesh should construct");
    let Ok(triangle) = triangle else {
        panic!("required test setup or expected result was missing");
    };
    let lasso = box_polygon(egui::pos2(180.0, 180.0), egui::pos2(220.0, 220.0));
    let (sel, total) = polygon_selected(triangle, &ortho_camera(), &lasso, false);
    assert_eq!(total, 1);
    assert_eq!(sel, 1, "a lasso inside a giant triangle must mark it");
}

#[test]
fn lasso_edge_crossing_big_triangle_marks_it() {
    let triangle = Mesh::new(
        Some("cross-tri".into()),
        vec![
            Vertex::at(Vec3::new(0.0, 40.0, 0.0)),
            Vertex::at(Vec3::new(-35.0, -40.0, 0.0)),
            Vertex::at(Vec3::new(35.0, -40.0, 0.0)),
        ],
        vec![0, 1, 2],
    );
    assert!(triangle.is_ok(), "triangle mesh should construct");
    let Ok(triangle) = triangle else {
        panic!("required test setup or expected result was missing");
    };
    let lasso = box_polygon(egui::pos2(10.0, 290.0), egui::pos2(390.0, 310.0));
    let (sel, total) = polygon_selected(triangle, &ortho_camera(), &lasso, false);
    assert_eq!(total, 1);
    assert_eq!(
        sel, 1,
        "a lasso edge slicing through a triangle must mark it"
    );
}

#[test]
fn a_dense_lasso_selects_the_region_it_covers() {
    let (scene, layer_id, camera, viewport) = dense_lasso_fixture();
    for radius in [55.0_f32, 120.0_f32] {
        let selection = lasso_over_dense_mesh(&scene, layer_id, &camera, viewport, radius);
        assert!(
            selection.selected_count() > 0,
            "the r={radius} lasso must select the disk it covers"
        );
    }
}

#[test]
fn diagonal_line_outline_selects_nothing() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        two_triangle_mesh(Some("degenerate outline"))
            .unwrap_or_else(|| panic!("valid fixture mesh")),
    ));
    let Some(mut selection) = FaceSelectionState::empty_for_layer(scene.meshes()[0].id(), 2) else {
        panic!("nonempty fixture selection");
    };
    selection.write_face(0, true);
    let before = selection.clone();
    let camera = ortho_camera();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let polygon = vec![
        egui::pos2(100.0, 100.0),
        egui::pos2(200.0, 200.0),
        egui::pos2(300.0, 300.0),
    ];
    for unmark in [false, true] {
        assert_eq!(
            selection.select_screen_polygon(
                &scene,
                &camera,
                ScreenPolygonSelectionRequest {
                    viewport_rect: viewport,
                    polygon_px: &polygon,
                    unmark,
                    through_mesh: true,
                },
            ),
            None,
            "a zero-area diagonal outline is not a valid selection region"
        );
        assert_eq!(selection, before);
    }
}
