//! Shared fixtures and tests for mesh repair.

use glam::DVec3;

use super::*;
use crate::topology::analysis::{connected_components, edge_incidence};
use crate::{EditVertex, MeshEditBuffers, MeshTopology};

mod debris;
mod degenerate;
mod errors;
mod holes;
mod manifold;
mod orientation;
mod seams;
mod weld;

fn v(position: [f32; 3]) -> EditVertex {
    EditVertex::at(position)
}

fn mesh(vertices: Vec<EditVertex>, indices: Vec<u32>) -> MeshEditBuffers {
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

/// Unit cube, 8 shared vertices, 12 outward-wound triangles (volume +1).
fn cube() -> MeshEditBuffers {
    let vertices = vec![
        v([0.0, 0.0, 0.0]),
        v([1.0, 0.0, 0.0]),
        v([1.0, 1.0, 0.0]),
        v([0.0, 1.0, 0.0]),
        v([0.0, 0.0, 1.0]),
        v([1.0, 0.0, 1.0]),
        v([1.0, 1.0, 1.0]),
        v([0.0, 1.0, 1.0]),
    ];
    let indices = vec![
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    mesh(vertices, indices)
}

fn soup(source: &MeshEditBuffers) -> MeshEditBuffers {
    let mut vertices = Vec::with_capacity(source.indices.len());
    let mut indices = Vec::with_capacity(source.indices.len());
    for &index in &source.indices {
        indices.push(vertices.len() as u32);
        vertices.push(source.vertices[index as usize]);
    }
    mesh(vertices, indices)
}

fn grid(n: usize) -> MeshEditBuffers {
    let mut vertices = Vec::with_capacity(n * n);
    for k in 0..n * n {
        vertices.push(v([(k % n) as f32, (k / n) as f32, 0.0]));
    }
    let mut indices = Vec::new();
    for y in 0..n - 1 {
        for x in 0..n - 1 {
            let i = (y * n + x) as u32;
            let nn = n as u32;
            indices.extend_from_slice(&[i, i + 1, i + nn + 1, i, i + nn + 1, i + nn]);
        }
    }
    mesh(vertices, indices)
}

/// Cup with a flat fan top missing one apex triangle and an open bottom.
fn cup_with_pinhole(sides: usize) -> MeshEditBuffers {
    let mut vertices = vec![v([0.0, 0.0, 1.0])];
    for ring_z in [1.0_f32, 0.0] {
        for i in 0..sides {
            let angle = std::f32::consts::TAU * (i as f32) / (sides as f32);
            vertices.push(v([angle.cos(), angle.sin(), ring_z]));
        }
    }
    let top = |i: usize| (1 + i % sides) as u32;
    let bottom = |i: usize| (1 + sides + i % sides) as u32;
    let mut indices = Vec::new();
    for i in 0..sides {
        if i != 0 {
            indices.extend_from_slice(&[0, top(i), top(i + 1)]);
        }
        indices.extend_from_slice(&[top(i), bottom(i), bottom(i + 1)]);
        indices.extend_from_slice(&[top(i), bottom(i + 1), top(i + 1)]);
    }
    mesh(vertices, indices)
}

fn flip_triangle(buffers: &mut MeshEditBuffers, triangle: usize) {
    buffers.indices.swap(triangle * 3 + 1, triangle * 3 + 2);
}

fn repair(buffers: &MeshEditBuffers) -> RepairResult {
    repair_mesh(buffers, RepairOptions::default()).expect("repair succeeds")
}

fn one_face_edge_count(buffers: &MeshEditBuffers) -> usize {
    edge_runs(buffers)
        .into_iter()
        .filter(|&count| count == 1)
        .count()
}

fn max_edge_face_count(buffers: &MeshEditBuffers) -> usize {
    edge_runs(buffers).into_iter().max().unwrap_or(0)
}

/// Face count for each undirected edge, in edge order.
fn edge_runs(buffers: &MeshEditBuffers) -> Vec<usize> {
    let incidence = edge_incidence(&buffers.indices);
    let mut runs = Vec::new();
    let mut start = 0;
    while start < incidence.len() {
        let mut end = start + 1;
        while end < incidence.len() && incidence[end].0 == incidence[start].0 {
            end += 1;
        }
        runs.push(end - start);
        start = end;
    }
    runs
}

fn has_no_repeated_directed_edge(buffers: &MeshEditBuffers) -> bool {
    let mut directed = Vec::with_capacity(buffers.indices.len());
    for tri in buffers.indices.as_chunks::<3>().0 {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            directed.push((a, b));
        }
    }
    directed.sort_unstable();
    directed.windows(2).all(|pair| pair[0] != pair[1])
}

fn signed_volume(buffers: &MeshEditBuffers) -> f64 {
    let mut six_volume = 0.0_f64;
    for tri in buffers.indices.as_chunks::<3>().0 {
        let p = |index: u32| {
            let position = buffers.vertices[index as usize].position;
            DVec3::new(
                f64::from(position[0]),
                f64::from(position[1]),
                f64::from(position[2]),
            )
        };
        six_volume += p(tri[0]).dot(p(tri[1]).cross(p(tri[2])));
    }
    six_volume / 6.0
}

fn component_count(buffers: &MeshEditBuffers) -> usize {
    let incidence = edge_incidence(&buffers.indices);
    connected_components(&buffers.indices, &incidence)
        .members
        .len()
}

/// Winding- and index-agnostic sorted triangle list, quantized to 1e-6.
fn triangle_position_set(buffers: &MeshEditBuffers) -> Vec<[[i64; 3]; 3]> {
    let quantize = |index: u32| {
        let p = buffers.vertices[index as usize].position;
        [
            (f64::from(p[0]) * 1e6).round() as i64,
            (f64::from(p[1]) * 1e6).round() as i64,
            (f64::from(p[2]) * 1e6).round() as i64,
        ]
    };
    let mut set: Vec<[[i64; 3]; 3]> = buffers
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let mut corners = [quantize(tri[0]), quantize(tri[1]), quantize(tri[2])];
            corners.sort_unstable();
            corners
        })
        .collect();
    set.sort_unstable();
    set
}

#[test]
fn repair_is_idempotent() {
    let mut messy = soup(&cube());
    for triangle in [0, 3, 7] {
        flip_triangle(&mut messy, triangle);
    }
    let base = messy.vertices.len() as u32;
    messy.vertices.push(v([100.0, 100.0, 100.0]));
    messy.vertices.push(v([100.001, 100.0, 100.0]));
    messy.vertices.push(v([100.0, 100.001, 100.0]));
    messy.indices.extend_from_slice(&[base, base + 1, base + 2]);

    let first = repair(&messy);
    assert!(first.report.changed_content());
    let second = repair(&first.mesh);
    assert!(!second.report.changed_content());
    assert_eq!(second.mesh, first.mesh);
    assert_eq!(second.report.output_vertices, first.mesh.vertices.len());
}

#[test]
fn repair_is_deterministic_and_shuffle_invariant() {
    let messy = soup(&cube());
    let first = repair(&messy);
    let second = repair(&messy);
    assert_eq!(first.mesh, second.mesh);
    assert_eq!(first.report, second.report);

    // Reverse triangle order; same content.
    let mut shuffled_indices = Vec::with_capacity(messy.indices.len());
    for tri in messy.indices.as_chunks::<3>().0.iter().rev() {
        shuffled_indices.extend_from_slice(tri);
    }
    let shuffled = mesh(messy.vertices.clone(), shuffled_indices);
    let third = repair(&shuffled);
    assert_eq!(third.report.welded_vertices, first.report.welded_vertices);
    assert_eq!(
        triangle_position_set(&third.mesh),
        triangle_position_set(&first.mesh)
    );
    assert!((signed_volume(&third.mesh) - signed_volume(&first.mesh)).abs() < 1e-9);
}

#[test]
fn clean_mesh_returns_exact_input_clone() {
    let mut clean = cube();
    // Stale, obviously wrong normals must survive a no-op repair untouched.
    for vertex in &mut clean.vertices {
        vertex.normal = [9.0, 9.0, 9.0];
    }
    let result = repair(&clean);
    assert!(!result.report.changed_content());
    assert_eq!(result.mesh, clean);
    assert_eq!(result.report.output_vertices, 8);
    assert_eq!(result.report.output_triangles, 12);
}

#[test]
fn unreferenced_vertices_are_dropped_from_a_clean_mesh() {
    let mut input = cube();
    input.vertices.push(v([5.0, 5.0, 5.0]));
    let result = repair(&input);
    assert_eq!(result.report.removed_unreferenced_vertices, 1);
    assert_eq!(result.mesh.vertices.len(), 8);
    assert_eq!(result.mesh.triangle_count(), 12);
    assert!(result.report.changed_content());
}

#[test]
fn translated_repair_preserves_distinct_vertices_contract_regression() {
    for offset in [1.0e6_f32, -1.0e6] {
        let mut clean = cube();
        for vertex in &mut clean.vertices {
            vertex.position[0] += offset;
            vertex.position[1] += offset;
            vertex.position[2] += offset;
        }
        let result = repair(&clean);
        assert_eq!(result.report.welded_vertices, 0);
        assert!(!result.report.changed_content());
        assert_eq!(result.mesh, clean);
    }
}
