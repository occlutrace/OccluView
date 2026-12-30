//! A thickness click reads the material of the clicked layer, not a gap beside it.

#![allow(clippy::expect_used, reason = "tests unwrap valid fixtures")]

use occluview_core::{Mesh, Scene, SceneMesh, Vertex};
use occluview_mesh_edit::scene::SectionPlane;

use super::super::*;

/// Appends an outward-wound closed box, 10 mm wide and deep, between two heights.
fn push_slab(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>, z: [f32; 2]) {
    let base = u32::try_from(vertices.len()).expect("fixture size");
    for height in z {
        for (x, y) in [(-5.0, -5.0), (5.0, -5.0), (5.0, 5.0), (-5.0, 5.0)] {
            vertices.push(Vertex::at(Vec3::new(x, y, height)));
        }
    }
    let faces = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    indices.extend(faces.as_flattened().iter().map(|index| base + index));
}

/// One layer holding a slab per height range.
fn slabs(name: &str, ranges: &[[f32; 2]]) -> SceneMesh {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for &range in ranges {
        push_slab(&mut vertices, &mut indices, range);
    }
    SceneMesh::new(Mesh::new(Some(name.into()), vertices, indices).expect("slabs"))
}

/// The reading of one thickness click at `x`, `z` in the y = 0 slice of `layers`.
fn thickness_at(layers: Vec<SceneMesh>, x: f32, z: f32) -> Option<f64> {
    let mut scene = Scene::new();
    for layer in layers {
        scene.add(layer);
    }
    let plane = SectionPlane::new(Vec3::Y, 0.0).expect("plane");
    let section = SceneSection::compute(&scene, plane);
    let cam = SliceCam {
        focus: Vec3::ZERO,
        normal: Vec3::Y,
        half_extent: 12.0,
    };
    let image = egui::Rect::from_min_size(egui::pos2(120.0, 340.0), egui::vec2(300.0, 300.0));
    let map = SlicePlaneMap::new(cam, image);
    let mut ruler = CutRuler::default();
    place_measurement(
        map.world_to_panel(Vec3::new(x, 0.0, z)),
        &map,
        &mut ruler,
        &RulerPlacement {
            cam,
            measure_mode: SliceMeasureMode::Thickness,
            magnet: true,
            section: Some(&section),
        },
    );
    ruler.thickness_reading_mm().map(f64::from)
}

#[test]
fn a_crown_wall_over_a_visible_die_reads_the_wall_and_not_the_cement_gap() {
    // Wall 0..1 mm, die top 0.05 mm under it.
    let layers = || {
        vec![
            slabs("crown", &[[0.0, 1.0]]),
            slabs("die", &[[-5.05, -0.05]]),
        ]
    };
    let inner = thickness_at(layers(), 1.3, 0.01).expect("inner contour");
    let outer = thickness_at(layers(), 1.3, 1.2).expect("outer contour");
    assert!(
        (inner - 1.0).abs() < 1e-3,
        "from the inner contour: {inner}"
    );
    assert!(
        (outer - 1.0).abs() < 1e-3,
        "from the outer contour: {outer}"
    );
    let die = thickness_at(layers(), 1.3, -0.06).expect("die top");
    assert!((die - 5.0).abs() < 1e-3, "through the die: {die}");
}

#[test]
fn a_cavity_between_two_walls_of_one_layer_is_not_a_wall() {
    // Walls 0..1 and 1.5..3 mm with a 0.5 mm cavity between them.
    let layer = || vec![slabs("crown", &[[0.0, 1.0], [1.5, 3.0]])];
    let lower = thickness_at(layer(), 1.3, 1.1).expect("lower wall");
    let upper = thickness_at(layer(), 1.3, 1.4).expect("upper wall");
    assert!((lower - 1.0).abs() < 1e-3, "lower wall: {lower}");
    assert!((upper - 1.5).abs() < 1e-3, "upper wall: {upper}");
}

/// An open 10 mm deep sheet over a tooth 4 mm wide, the gum beside it and a palate wall
/// facing the tooth 2 mm away: a scan with nothing under it.
fn open_scan() -> SceneMesh {
    let profile = [
        [-2.0, 0.0],
        [-2.0, 3.0],
        [2.0, 3.0],
        [2.0, 0.0],
        [4.0, 0.0],
        [4.0, 3.0],
    ];
    let mut vertices = Vec::new();
    for [x, z] in profile {
        vertices.push(Vertex::at(Vec3::new(x, -5.0, z)));
        vertices.push(Vertex::at(Vec3::new(x, 5.0, z)));
    }
    let indices = (0..5_u32)
        .map(|span| span * 2)
        .flat_map(|at| [at, at + 2, at + 3, at, at + 3, at + 1])
        .collect();
    SceneMesh::new(Mesh::new(Some("scan".into()), vertices, indices).expect("scan"))
}

#[test]
fn an_open_scan_is_measured_behind_its_surface_only() {
    for mirror in [1.0, -1.0] {
        let layer = || {
            let transform = glam::Affine3A::from_scale(Vec3::new(mirror, 1.0, 1.0));
            vec![open_scan().with_transform(transform)]
        };
        for x in [-2.2, 2.2] {
            let tooth = thickness_at(layer(), x * mirror, 1.0).expect("tooth side");
            assert!((tooth - 4.0).abs() < 1e-3, "tooth from {x}: {tooth}");
        }
        let palate = thickness_at(layer(), 3.8 * mirror, 1.0);
        assert_eq!(palate, None, "the 2 mm of air to the tooth is no wall");
    }
}
