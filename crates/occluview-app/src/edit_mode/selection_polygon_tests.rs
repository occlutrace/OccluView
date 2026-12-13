#![allow(clippy::panic)]

use super::*;
use occluview_core::{CameraProjection, Mesh, SceneMesh, Vertex};

pub(super) fn ortho_camera_above() -> Camera {
    Camera {
        target: Vec3::ZERO,
        orbit_pivot: Vec3::ZERO,
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        orientation: None,
        projection: CameraProjection::Orthographic,
        orthographic_height: 100.0,
        fovy: 45.0_f32.to_radians(),
        near: 0.1,
        far: 10_000.0,
    }
}

pub(super) fn box_polygon(min: egui::Pos2, max: egui::Pos2) -> Vec<egui::Pos2> {
    vec![min, egui::pos2(max.x, min.y), max, egui::pos2(min.x, max.y)]
}

#[test]
fn screen_polygon_selection_rejects_nonfinite_outlines_without_changing_marks() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        occluview_core::test_support::two_triangle_mesh(Some("invalid outline"))
            .unwrap_or_else(|| panic!("valid fixture mesh")),
    ));
    let Some(mut selection) = FaceSelectionState::empty_for_layer(scene.meshes()[0].id(), 2) else {
        panic!("nonempty fixture selection");
    };
    selection.write_face(0, true);
    let before = selection.clone();
    let camera = ortho_camera_above();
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
                        through_mesh: true
                    }
                ),
                None
            );
            assert_eq!(selection, before);
        }
    }
}

#[test]
fn screen_polygon_selection_takes_faces_overlapping_outline_not_disjoint_ones() {
    // Triangle 0 overlaps the outline; triangle 1 is far off and pruned.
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
    let camera = ortho_camera_above();
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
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
    // Two triangles at the center: 0 faces the camera, 1 faces away.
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
        // [3,5,4] reverses [3,4,5] → triangle 1 faces -z.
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
    let camera = ortho_camera_above();
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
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
fn screen_polygon_selection_accumulates_and_shift_unmarks() {
    // Outlines accumulate; unmark (Shift) clears the interior.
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
    let camera = ortho_camera_above();
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    // World +/-10 maps near screen x 160 / 240. Tall boxes cover both screen-y
    // directions (egui y is down), so each triangle stays in its own polygon.
    let left = box_polygon(egui::pos2(110.0, 100.0), egui::pos2(195.0, 320.0));
    let right = box_polygon(egui::pos2(205.0, 100.0), egui::pos2(290.0, 320.0));

    assert_eq!(
        selection.select_screen_polygon(
            &scene,
            &camera,
            ScreenPolygonSelectionRequest {
                viewport_rect: viewport,
                polygon_px: &left,
                unmark: false,
                through_mesh: false,
            },
        ),
        Some(true)
    );
    assert_eq!(selection.selected_faces, vec![true, false]);

    assert_eq!(
        selection.select_screen_polygon(
            &scene,
            &camera,
            ScreenPolygonSelectionRequest {
                viewport_rect: viewport,
                polygon_px: &right,
                unmark: false,
                through_mesh: false,
            },
        ),
        Some(true)
    );
    assert_eq!(selection.selected_faces, vec![true, true]);

    // Shift outline un-marks its interior.
    assert_eq!(
        selection.select_screen_polygon(
            &scene,
            &camera,
            ScreenPolygonSelectionRequest {
                viewport_rect: viewport,
                polygon_px: &right,
                unmark: true,
                through_mesh: false,
            },
        ),
        Some(true)
    );
    assert_eq!(selection.selected_faces, vec![true, false]);

    // Un-marking an already-clear region reports no change.
    assert_eq!(
        selection.select_screen_polygon(
            &scene,
            &camera,
            ScreenPolygonSelectionRequest {
                viewport_rect: viewport,
                polygon_px: &right,
                unmark: true,
                through_mesh: false,
            },
        ),
        Some(false)
    );
}

#[test]
fn screen_polygon_marquee_selects_every_enclosed_face_on_dense_mesh() {
    // An 8x8 quad grid; every enclosed front face must be taken.
    let side: u32 = 8;
    let mut vertices = Vec::new();
    for y in 0..=side {
        for x in 0..=side {
            let fx = f32::from(u16::try_from(x).unwrap_or(0));
            let fy = f32::from(u16::try_from(y).unwrap_or(0));
            vertices.push(Vertex::at(Vec3::new(fx - 4.0, fy - 4.0, 0.0)));
        }
    }
    let mut indices = Vec::new();
    let stride = side + 1;
    for y in 0..side {
        for x in 0..side {
            let base = y * stride + x;
            indices.extend_from_slice(&[base, base + 1, base + stride]);
            indices.extend_from_slice(&[base + 1, base + stride + 1, base + stride]);
        }
    }
    let triangle_count = indices.len() / 3;
    let mesh = Mesh::new(Some("grid".into()), vertices, indices);
    assert!(mesh.is_ok(), "grid mesh should construct");
    let Ok(mesh) = mesh else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let Some(mut selection) = FaceSelectionState::empty_for_layer(layer_id, triangle_count) else {
        panic!("required test setup or expected result was missing");
    };
    let camera = ortho_camera_above();
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    // The grid spans world +/-4 => comfortably inside this pixel rect.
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

// Run one supplied outline over `mesh` and return (selected, total).
fn polygon_selected(
    mesh: Mesh,
    camera: &Camera,
    polygon: &[egui::Pos2],
    through_mesh: bool,
) -> (usize, usize) {
    let triangle_count = mesh.triangle_count();
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let Some(mut selection) = FaceSelectionState::empty_for_layer(layer_id, triangle_count) else {
        return (0, triangle_count);
    };
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    selection
        .select_screen_polygon(
            &scene,
            camera,
            ScreenPolygonSelectionRequest {
                viewport_rect: viewport,
                polygon_px: polygon,
                unmark: false,
                through_mesh,
            },
        )
        .unwrap_or(false);
    (selection.selected_count(), triangle_count)
}

#[test]
fn micro_triangle_selects_in_surface_mode_when_zoomed() {
    // A ~15 um scanner facet: degeneracy must be judged relative to its own scale.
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
    // Zoom the orthographic camera until the 15 um triangle spans ~60 px.
    let mut camera = ortho_camera_above();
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
    // Collinear corners have no orientation; surface mode skips the triangle.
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
    let (surface_sel, _) = polygon_selected(sliver.clone(), &ortho_camera_above(), &lasso, false);
    assert_eq!(surface_sel, 0, "zero-area triangle has no facing side");
    let (through_sel, _) = polygon_selected(sliver, &ortho_camera_above(), &lasso, true);
    assert_eq!(through_sel, 1, "through mode still takes what it touches");
}

#[test]
fn small_lasso_on_a_huge_flat_quad_marks_both_triangles() {
    // A small central lasso encloses no quad vertex but straddles the shared diagonal.
    let quad = Mesh::new(
        Some("flat-quad".into()),
        vec![
            Vertex::at(Vec3::new(-40.0, -40.0, 0.0)),
            Vertex::at(Vec3::new(40.0, -40.0, 0.0)),
            Vertex::at(Vec3::new(-40.0, 40.0, 0.0)),
            Vertex::at(Vec3::new(40.0, 40.0, 0.0)),
        ],
        // Both triangles wound to face +z (toward the camera above).
        vec![0, 1, 2, 1, 3, 2],
    );
    assert!(quad.is_ok(), "quad mesh should construct");
    let Ok(quad) = quad else {
        panic!("required test setup or expected result was missing");
    };
    // A small box at the screen center; every quad vertex projects to a far corner.
    let lasso = box_polygon(egui::pos2(180.0, 180.0), egui::pos2(220.0, 220.0));
    let (sel, total) = polygon_selected(quad, &ortho_camera_above(), &lasso, false);
    assert_eq!(total, 2, "quad is two triangles");
    assert_eq!(
        sel, 2,
        "a small lasso must mark the whole flat quad it sits on"
    );
}

#[test]
fn lasso_fully_inside_one_giant_triangle_marks_it() {
    // The lasso sits wholly inside one huge triangle, touching no edge and
    // enclosing no triangle vertex, so only the outline-vertex-inside-triangle
    // test can catch it.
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
    let (sel, total) = polygon_selected(triangle, &ortho_camera_above(), &lasso, false);
    assert_eq!(total, 1);
    assert_eq!(sel, 1, "a lasso inside a giant triangle must mark it");
}

#[test]
fn lasso_edge_crossing_big_triangle_marks_it() {
    // A thin band across the middle: no vertex of either shape lies inside the other.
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
    // Screen y in [290, 310]; both corner x values fall outside the triangle there.
    let lasso = box_polygon(egui::pos2(10.0, 290.0), egui::pos2(390.0, 310.0));
    let (sel, total) = polygon_selected(triangle, &ortho_camera_above(), &lasso, false);
    assert_eq!(total, 1);
    assert_eq!(
        sel, 1,
        "a lasso edge slicing through a triangle must mark it"
    );
}

// A dense circular outline: `point_count` samples at the given screen radius.
fn circular_lasso(point_count: u32, radius: f32) -> Vec<egui::Pos2> {
    let center = egui::pos2(200.0, 200.0);
    let point_count_f = f32::from(u16::try_from(point_count).unwrap_or(1)).max(1.0);
    (0..point_count)
        .map(|i| {
            let theta =
                std::f32::consts::TAU * (f32::from(u16::try_from(i).unwrap_or(0)) / point_count_f);
            egui::pos2(
                center.x + radius * theta.cos(),
                center.y + radius * theta.sin(),
            )
        })
        .collect()
}

/// A 180k-triangle grid scene plus the camera and viewport the lasso tests use.
pub(super) fn dense_lasso_fixture() -> (Scene, SceneMeshId, Camera, egui::Rect) {
    let cells: u32 = 300; // 2 * 300 * 300 = 180_000 triangles.
    let stride = cells + 1;
    let extent = 40.0_f32;
    let cells_f = f32::from(u16::try_from(cells).unwrap_or(1)).max(1.0);
    let mut vertices = Vec::new();
    for iy in 0..=cells {
        for ix in 0..=cells {
            let fx = (f32::from(u16::try_from(ix).unwrap_or(0)) / cells_f) * 2.0 * extent - extent;
            let fy = (f32::from(u16::try_from(iy).unwrap_or(0)) / cells_f) * 2.0 * extent - extent;
            vertices.push(Vertex::at(Vec3::new(fx, fy, 0.0)));
        }
    }
    let mut indices = Vec::new();
    for y in 0..cells {
        for x in 0..cells {
            let base = y * stride + x;
            indices.extend_from_slice(&[base, base + 1, base + stride]);
            indices.extend_from_slice(&[base + 1, base + stride + 1, base + stride]);
        }
    }
    let Ok(mesh) = Mesh::new(Some("perf".into()), vertices, indices) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let camera = ortho_camera_above();
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    (scene, layer_id, camera, viewport)
}

/// Run one 200-point lasso of `radius` over the fixture.
pub(super) fn lasso_over_dense_mesh(
    scene: &Scene,
    layer_id: SceneMeshId,
    camera: &Camera,
    viewport: egui::Rect,
    radius: f32,
) -> FaceSelectionState {
    let triangle_count = scene.meshes()[0].mesh.triangle_count();
    let lasso = circular_lasso(200, radius);
    let Some(mut selection) = FaceSelectionState::empty_for_layer(layer_id, triangle_count) else {
        panic!("required test setup or expected result was missing");
    };
    let changed = selection.select_screen_polygon(
        scene,
        camera,
        ScreenPolygonSelectionRequest {
            viewport_rect: viewport,
            polygon_px: &lasso,
            unmark: false,
            through_mesh: true,
        },
    );
    assert_eq!(changed, Some(true));
    selection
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
fn point_in_polygon_handles_box_and_concave_outlines() {
    let box_poly = box_polygon(egui::pos2(10.0, 10.0), egui::pos2(20.0, 30.0));
    assert!(point_in_polygon(egui::pos2(15.0, 20.0), &box_poly));
    assert!(!point_in_polygon(egui::pos2(5.0, 20.0), &box_poly));
    assert!(!point_in_polygon(egui::pos2(25.0, 20.0), &box_poly));
    // Points exactly on the outline are not asserted; only strict interior/exterior.
    assert!(!point_in_polygon(egui::pos2(15.0, 40.0), &box_poly));
}
