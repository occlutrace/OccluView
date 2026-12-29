//! Fixtures shared by the bridge-split test files; each file owns one subject.

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;

use crate::{BridgeSplitRequest, EditVertex, MeshEditBuffers, MeshTopology};

mod cap;
mod clip;
mod hostile;
mod manifold;
mod planar_cap;
mod preflight;
mod rims;

fn request() -> BridgeSplitRequest {
    BridgeSplitRequest {
        center: Vec3::ZERO,
        normal: Vec3::X,
        kerf_mm: 0.05,
        disc_radius_mm: 60.0,
        max_disc_radius_mm: 60.0,
    }
}

fn closed_cube() -> MeshEditBuffers {
    let positions = [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ];
    let indices = vec![
        0, 2, 1, 0, 3, 2, // -Z
        4, 5, 6, 4, 6, 7, // +Z
        0, 1, 5, 0, 5, 4, // -Y
        3, 7, 6, 3, 6, 2, // +Y
        0, 4, 7, 0, 7, 3, // -X
        1, 2, 6, 1, 6, 5, // +X
    ];
    MeshEditBuffers {
        vertices: positions.into_iter().map(EditVertex::at).collect(),
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

/// Closed cube with one unshared vertex per triangle corner, a unique UV per
/// corner and a color per triangle.
fn exploded_cube_with_payload_seams() -> MeshEditBuffers {
    let indexed = closed_cube();
    let mut vertices = Vec::with_capacity(indexed.indices.len());
    let mut indices = Vec::with_capacity(indexed.indices.len());
    for (corner, &source_index) in indexed.indices.iter().enumerate() {
        let mut vertex = indexed.vertices[source_index as usize];
        let face = corner / 3;
        vertex.uv = [face as f32 / 12.0, (corner % 3) as f32 / 2.0];
        vertex.color = [face as u8, 255_u8.saturating_sub(face as u8), 127, 255];
        vertices.push(vertex);
        indices.push(u32::try_from(corner).expect("small fixture"));
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

/// Closed cube with one unshared vertex per triangle corner and identical vertex attributes.
fn exploded_cube_with_uniform_payload() -> MeshEditBuffers {
    let indexed = closed_cube();
    let mut vertices = Vec::with_capacity(indexed.indices.len());
    let mut indices = Vec::with_capacity(indexed.indices.len());
    for (corner, &source_index) in indexed.indices.iter().enumerate() {
        vertices.push(indexed.vertices[source_index as usize]);
        indices.push(u32::try_from(corner).expect("small fixture"));
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn translated_cube(offset: Vec3) -> MeshEditBuffers {
    let mut cube = closed_cube();
    for vertex in &mut cube.vertices {
        let position = Vec3::from_array(vertex.position) + offset;
        vertex.position = position.to_array();
    }
    cube
}

fn closed_u_prism() -> MeshEditBuffers {
    closed_voxel_union([
        (-2, -2, 0),
        (-2, -1, 0),
        (-2, 0, 0),
        (-1, -2, 0),
        (0, -2, 0),
        (1, -2, 0),
        (-1, 0, 0),
        (0, 0, 0),
        (1, 0, 0),
    ])
}

/// Closed surface of a unit-cell union: every exposed cell face becomes two
/// triangles, with vertices shared by lattice coordinate.
fn closed_voxel_union<const N: usize>(cells: [(i32, i32, i32); N]) -> MeshEditBuffers {
    let occupied: BTreeSet<(i32, i32, i32)> = cells.into_iter().collect();
    let directions = [
        ((-1, 0, 0), 0),
        ((1, 0, 0), 1),
        ((0, -1, 0), 2),
        ((0, 1, 0), 3),
        ((0, 0, -1), 4),
        ((0, 0, 1), 5),
    ];
    let mut vertex_ids: BTreeMap<(i32, i32, i32), u32> = BTreeMap::new();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let face_corners = |cell: (i32, i32, i32), side: usize| {
        let (x, y, z) = cell;
        match side {
            0 => [(x, y, z), (x, y, z + 1), (x, y + 1, z + 1), (x, y + 1, z)],
            1 => [
                (x + 1, y, z),
                (x + 1, y + 1, z),
                (x + 1, y + 1, z + 1),
                (x + 1, y, z + 1),
            ],
            2 => [(x, y, z), (x + 1, y, z), (x + 1, y, z + 1), (x, y, z + 1)],
            3 => [
                (x, y + 1, z),
                (x, y + 1, z + 1),
                (x + 1, y + 1, z + 1),
                (x + 1, y + 1, z),
            ],
            4 => [(x, y, z), (x, y + 1, z), (x + 1, y + 1, z), (x + 1, y, z)],
            _ => [
                (x, y, z + 1),
                (x + 1, y, z + 1),
                (x + 1, y + 1, z + 1),
                (x, y + 1, z + 1),
            ],
        }
    };
    for &cell in &occupied {
        for &(direction, side) in &directions {
            let neighbor = (
                cell.0 + direction.0,
                cell.1 + direction.1,
                cell.2 + direction.2,
            );
            if occupied.contains(&neighbor) {
                continue;
            }
            let corners = face_corners(cell, side);
            let mut face = [0_u32; 4];
            for (slot, coordinate) in corners.into_iter().enumerate() {
                face[slot] = if let Some(&existing) = vertex_ids.get(&coordinate) {
                    existing
                } else {
                    let index = u32::try_from(vertices.len()).expect("small fixture");
                    vertices.push(EditVertex::at([
                        coordinate.0 as f32,
                        coordinate.1 as f32,
                        coordinate.2 as f32,
                    ]));
                    vertex_ids.insert(coordinate, index);
                    index
                };
            }
            indices.extend([face[0], face[1], face[2], face[0], face[2], face[3]]);
        }
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

#[test]
fn split_succeeds_when_flat_face_lies_on_kerf_plane() {
    let scale = 0.025_f32;
    let mut mesh = closed_voxel_union([
        (-2, 0, 0),
        (-1, 0, 0),
        (-2, 0, 1),
        (-1, 0, 1),
        (0, 0, 1),
        (1, 0, 1),
        (1, 0, 0),
    ]);
    for vertex in &mut mesh.vertices {
        vertex.position = vertex.position.map(|coordinate| coordinate * scale);
    }
    crate::validate_bridge_split(&mesh, request()).expect("the fixture is a valid split input");

    let result = crate::split_bridge(&mesh, request()).expect(
        "split_bridge must split a closed manifold that reaches past both kerf planes \
         even when one flat face lies on a plane",
    );
    assert_eq!(crate::validate_bridge_split_part(&result.part_a), Ok(1));
    assert_eq!(crate::validate_bridge_split_part(&result.part_b), Ok(1));
    let positive_min = result
        .part_a
        .vertices
        .iter()
        .map(|vertex| vertex.position[0])
        .fold(f32::INFINITY, f32::min);
    let negative_max = result
        .part_b
        .vertices
        .iter()
        .map(|vertex| vertex.position[0])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        (positive_min - negative_max - 0.05).abs() <= 1.0e-6,
        "the halves must keep the requested 0.05 mm kerf, got {positive_min} - {negative_max}"
    );
}
