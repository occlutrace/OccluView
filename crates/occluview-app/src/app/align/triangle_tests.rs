#![expect(clippy::expect_used, reason = "Test meshes expect construction to succeed.")]

use glam::Vec3;
use occluview_core::{Mesh, SceneMesh, Vertex};

#[test]
fn an_overflowing_triangle_falls_back_to_the_z_normal() {
    let mesh = Mesh::new(
        Some("overflow".to_string()),
        vec![
            Vertex::at(Vec3::new(1.0e20, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0e20, 0.0)),
            Vertex::at(Vec3::new(0.0, 0.0, 1.0e20)),
        ],
        vec![0, 1, 2],
    )
    .expect("test mesh");

    assert_eq!(
        super::triangle_normal(&SceneMesh::new(mesh), 0),
        Vec3::Z,
        "an overflowing cross product must not become a pair normal",
    );
}

#[test]
fn an_out_of_range_triangle_index_falls_back_to_the_z_normal() {
    let mesh = Mesh::new(
        Some("out-of-range".to_string()),
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("test mesh");

    assert_eq!(
        super::triangle_normal(&SceneMesh::new(mesh), 1),
        Vec3::Z,
        "a triangle index past the mesh must not reach a pair normal"
    );
}

#[test]
fn a_collinear_triangle_falls_back_to_the_z_normal() {
    let mesh = Mesh::new(
        Some("collinear".to_string()),
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::new(2.0, 0.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("test mesh");

    assert_eq!(
        super::triangle_normal(&SceneMesh::new(mesh), 0),
        Vec3::Z,
        "a collinear triangle must not become a pair normal",
    );
}

#[test]
fn a_valid_triangle_keeps_its_geometric_normal() {
    let mesh = Mesh::new(
        Some("in-plane".to_string()),
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::Y),
            Vertex::at(Vec3::Z),
        ],
        vec![0, 1, 2],
    )
    .expect("test mesh");

    assert_eq!(
        super::triangle_normal(&SceneMesh::new(mesh), 0),
        Vec3::X,
        "a valid triangle must keep its own normal, not the +Z fallback",
    );
}
