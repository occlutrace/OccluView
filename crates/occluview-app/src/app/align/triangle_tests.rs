#![allow(clippy::expect_used)]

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
