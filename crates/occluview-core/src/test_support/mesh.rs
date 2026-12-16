//! Shared mesh fixtures for core tests.

use glam::Vec3;

use crate::{CoreError, Mesh, MeshBuilder, Vertex};

/// Triangle with vertices at the origin, `X`, and `Y`. Returns `None` if the data is rejected.
pub fn simple_triangle_mesh(name: Option<&str>) -> Option<Mesh> {
    Mesh::new(
        name.map(str::to_owned),
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .ok()
}

/// Two triangles in the XY plane sharing no vertex. Returns `None` when the mesh data is rejected.
pub fn two_triangle_mesh(name: Option<&str>) -> Option<Mesh> {
    Mesh::new(
        name.map(str::to_owned),
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
            Vertex::at(Vec3::new(2.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(3.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(2.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .ok()
}

/// Square spanning `-1..=1` in X and Y as two triangles; `None` if the data is rejected.
pub fn quad_mesh(name: Option<&str>) -> Option<Mesh> {
    Mesh::new(
        name.map(str::to_owned),
        vec![
            Vertex::at(Vec3::new(-1.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(1.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(1.0, 1.0, 0.0)),
            Vertex::at(Vec3::new(-1.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
    .ok()
}

/// Single triangle carrying a normal, vertex colors, and UVs.
pub fn colored_uv_triangle_mesh(name: Option<&str>) -> Result<Mesh, CoreError> {
    Mesh::new(
        name.map(str::to_owned),
        vec![
            Vertex::at(Vec3::ZERO)
                .with_normal(Vec3::Z)
                .with_color([210, 180, 120, 255])
                .with_uv([0.0, 0.0]),
            Vertex::at(Vec3::X)
                .with_normal(Vec3::Z)
                .with_color([220, 170, 110, 255])
                .with_uv([1.0, 0.0]),
            Vertex::at(Vec3::Y)
                .with_normal(Vec3::Z)
                .with_color([230, 160, 100, 255])
                .with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
}

/// Five-by-three vertex grid raised in the middle row, for coarse relief tests.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the 5x3 grid keeps every index in u32 range and every coordinate exact in f32"
)]
pub fn coarse_ridge_mesh() -> Result<Mesh, CoreError> {
    let mut vertices = Vec::new();
    for j in 0..3usize {
        for i in 0..5usize {
            let x = i as f32 * 4.0 - 8.0;
            let y = j as f32 * 4.0 - 4.0;
            let z = if j == 1 { 4.0 } else { 0.0 };
            vertices.push(Vertex::at(Vec3::new(x, y, z)));
        }
    }
    let mut indices = Vec::new();
    let idx = |i: usize, j: usize| (j * 5 + i) as u32;
    for j in 0..2usize {
        for i in 0..4usize {
            indices.extend_from_slice(&[idx(i, j), idx(i + 1, j), idx(i + 1, j + 1)]);
            indices.extend_from_slice(&[idx(i, j), idx(i + 1, j + 1), idx(i, j + 1)]);
        }
    }
    Mesh::new(Some("coarse-ridge".to_string()), vertices, indices)
}

/// Single triangle in the XY plane built through [`MeshBuilder`].
pub fn render_triangle_mesh() -> Result<Mesh, CoreError> {
    let mut builder = MeshBuilder::new();
    let a = builder.push_vertex(Vertex::at(Vec3::new(-0.5, -0.5, 0.0)).with_normal(Vec3::Z));
    let b = builder.push_vertex(Vertex::at(Vec3::new(0.5, -0.5, 0.0)).with_normal(Vec3::Z));
    let c = builder.push_vertex(Vertex::at(Vec3::new(0.0, 0.5, 0.0)).with_normal(Vec3::Z));
    builder.push_triangle(a, b, c);
    builder.build()
}
