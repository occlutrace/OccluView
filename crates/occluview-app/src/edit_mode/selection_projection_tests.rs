#![allow(clippy::panic)]

use super::*;
use occluview_core::{Mesh, SceneMesh, Vertex};

use super::polygon_tests::{box_polygon, ortho_camera_above};

#[test]
fn selection_projection_rejects_invalid_camera_scale_and_viewport() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let camera = ortho_camera_above();
    let Some(projector) = OrthoProjector::new(&camera, viewport) else {
        panic!("valid projection");
    };
    assert!(projector.project(Vec3::new(f32::MAX, 0.0, 0.0)).is_none());
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut camera = ortho_camera_above();
        camera.target.x = invalid;
        assert!(OrthoProjector::new(&camera, viewport).is_none());
        let viewport =
            egui::Rect::from_min_size(egui::pos2(invalid, 0.0), egui::vec2(400.0, 400.0));
        assert!(OrthoProjector::new(&ortho_camera_above(), viewport).is_none());
    }
    for height in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
        let mut camera = ortho_camera_above();
        camera.orthographic_height = height;
        assert!(
            OrthoProjector::new(&camera, viewport).is_none(),
            "height {height}"
        );
    }
    let camera = ortho_camera_above();
    for width in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 400.0));
        assert!(
            OrthoProjector::new(&camera, viewport).is_none(),
            "width {width}"
        );
    }
}

// Run a full-viewport polygon over `mesh` and return (selected, total); only
// the front-facing test can reject a face.
fn surface_selected(mesh: Mesh, camera: &Camera) -> (usize, usize) {
    let triangle_count = mesh.triangle_count();
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let Some(mut selection) = FaceSelectionState::empty_for_layer(layer_id, triangle_count) else {
        return (0, triangle_count);
    };
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    let polygon = box_polygon(egui::pos2(5.0, 5.0), egui::pos2(395.0, 395.0));
    selection
        .select_screen_polygon(
            &scene,
            camera,
            ScreenPolygonSelectionRequest {
                viewport_rect: viewport,
                polygon_px: &polygon,
                unmark: false,
                through_mesh: false,
            },
        )
        .unwrap_or(false);
    (selection.selected_count(), triangle_count)
}

fn rot_x(p: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    Vec3::new(p.x, p.y * c - p.z * s, p.y * s + p.z * c)
}

fn rot_y(p: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    Vec3::new(p.x * c + p.z * s, p.y, -p.x * s + p.z * c)
}

/// Flat grid facing +z, rotated by `rotate` and translated by `offset`.
/// Outward-wound (normal +z before rotation).
fn grid_plane(side: u32, extent: f32, rotate: impl Fn(Vec3) -> Vec3, offset: Vec3) -> Mesh {
    let side_f = f32::from(u16::try_from(side).unwrap_or(1)).max(1.0);
    let mut vertices = Vec::new();
    for iy in 0..=side {
        for ix in 0..=side {
            let fx = (f32::from(u16::try_from(ix).unwrap_or(0)) / side_f) * 2.0 * extent - extent;
            let fy = (f32::from(u16::try_from(iy).unwrap_or(0)) / side_f) * 2.0 * extent - extent;
            vertices.push(Vertex::at(rotate(Vec3::new(fx, fy, 0.0)) + offset));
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
    Mesh::new(Some("grid".into()), vertices, indices).unwrap_or_else(|_| Mesh::empty())
}

/// Outward-wound annular cap from 10 to 75 degrees off the pole; `front` faces
/// the camera. The range avoids the coincident-pole degenerate fan and the
/// grazing equator, so every face is a clean, non-degenerate front/back face.
fn hemisphere(rings: u32, segs: u32, radius: f32, front: bool) -> Mesh {
    let sign = if front { 1.0 } else { -1.0 };
    let phi_min = 10.0_f32.to_radians();
    let phi_max = 75.0_f32.to_radians();
    let rings_f = f32::from(u16::try_from(rings).unwrap_or(1)).max(1.0);
    let segs_f = f32::from(u16::try_from(segs).unwrap_or(1)).max(1.0);
    let mut vertices = Vec::new();
    for r in 0..=rings {
        let t = f32::from(u16::try_from(r).unwrap_or(0)) / rings_f;
        let phi = phi_min + (phi_max - phi_min) * t;
        let z = sign * radius * phi.cos();
        let rr = radius * phi.sin();
        for s in 0..=segs {
            let theta = std::f32::consts::TAU * (f32::from(u16::try_from(s).unwrap_or(0)) / segs_f);
            vertices.push(Vertex::at(Vec3::new(rr * theta.cos(), rr * theta.sin(), z)));
        }
    }
    let stride = segs + 1;
    let mut indices = Vec::new();
    for r in 0..rings {
        for s in 0..segs {
            let base = r * stride + s;
            if front {
                indices.extend_from_slice(&[base, base + stride, base + 1]);
                indices.extend_from_slice(&[base + 1, base + stride, base + stride + 1]);
            } else {
                indices.extend_from_slice(&[base, base + 1, base + stride]);
                indices.extend_from_slice(&[base + 1, base + stride + 1, base + stride]);
            }
        }
    }
    Mesh::new(Some("hemi".into()), vertices, indices).unwrap_or_else(|_| Mesh::empty())
}

#[test]
fn surface_selects_flat_plane_facing_camera() {
    // A flat grid squarely facing the camera: every front face is enclosed
    // and selected. Guards against ever culling a plainly-visible flat area.
    let (sel, total) = surface_selected(
        grid_plane(16, 30.0, |p| p, Vec3::ZERO),
        &ortho_camera_above(),
    );
    assert_eq!(sel, total, "flat facing plane must fully select");
}

#[test]
fn surface_selects_tilted_planes() {
    // Rotated about X across a wide oblique range; still fully front-facing
    // (normal keeps a positive component toward the viewer), so all select.
    for &tilt in &[30.0_f32, 60.0, 85.0] {
        let a = tilt.to_radians();
        let (sel, total) = surface_selected(
            grid_plane(16, 30.0, move |p| rot_x(p, a), Vec3::ZERO),
            &ortho_camera_above(),
        );
        assert_eq!(sel, total, "tilted plane {tilt}deg must fully select");
    }
}

#[test]
fn surface_selects_oblique_flat_patch_offset_from_view_axis() {
    // An oblique, laterally offset flat patch: with one constant view direction
    // every face stays front-facing.
    for &beta in &[70.0_f32, 78.0, 84.0] {
        let a = beta.to_radians();
        for &off_x in &[20.0_f32, 30.0] {
            let (sel, total) = surface_selected(
                grid_plane(12, 5.0, move |p| rot_y(p, a), Vec3::new(off_x, 0.0, 0.0)),
                &ortho_camera_above(),
            );
            assert_eq!(
                sel, total,
                "oblique front-facing flat patch beta={beta} offX={off_x} must fully select"
            );
        }
    }
}

#[test]
fn surface_selects_dome_front_but_not_back() {
    // A dome facing the camera fully selects (all front-facing); the same
    // dome turned away selects nothing (all back-facing). The front-facing
    // gate must keep culling true back faces.
    let (front_sel, front_total) =
        surface_selected(hemisphere(16, 24, 30.0, true), &ortho_camera_above());
    assert_eq!(front_sel, front_total, "front dome must fully select");
    assert!(front_total > 0, "front dome must have faces");

    let (back_sel, _) = surface_selected(hemisphere(16, 24, 30.0, false), &ortho_camera_above());
    assert_eq!(back_sel, 0, "back-facing dome must select nothing");
}

#[test]
fn surface_selects_by_geometry_ignoring_stored_vertex_normals() {
    // A plane built with authored -z normals. Mesh::new repairs them to +z on a
    // mesh this size, so this selects the repaired plane; keeping authored
    // normals needs Mesh::new_preserving_sculpt_normals.
    let side: u32 = 16;
    let side_f = f32::from(u16::try_from(side).unwrap_or(1)).max(1.0);
    let extent = 20.0_f32;
    let mut vertices = Vec::new();
    for iy in 0..=side {
        for ix in 0..=side {
            let fx = (f32::from(u16::try_from(ix).unwrap_or(0)) / side_f) * 2.0 * extent - extent;
            let fy = (f32::from(u16::try_from(iy).unwrap_or(0)) / side_f) * 2.0 * extent - extent;
            vertices.push(Vertex::at(Vec3::new(fx, fy, 0.0)).with_normal(Vec3::NEG_Z));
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
    let Ok(plane) = Mesh::new(Some("hostile".into()), vertices, indices) else {
        panic!("required test setup or expected result was missing");
    };
    let (sel, total) = surface_selected(plane, &ortho_camera_above());
    assert!(
        total > 0 && sel > total * 3 / 4,
        "flat plane must mostly select from geometry despite hostile stored normals: {sel}/{total}"
    );
}
