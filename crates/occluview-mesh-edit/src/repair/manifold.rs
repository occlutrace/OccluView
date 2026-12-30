//! Split non-manifold edges and bowtie vertices.

use super::{RepairReport, edge_incidence, triangle_area_f64};
use crate::topology::pinch::{push_duplicate_vertex, split_vertex_fans};
use crate::{MeshEditBuffers, MeshEditError};

/// Split each edge with more than two faces, keeping the two largest by area on the original edge.
pub(super) fn split_edges(
    mesh: &mut MeshEditBuffers,
    report: &mut RepairReport,
) -> Result<(), MeshEditError> {
    let incidence = edge_incidence(&mesh.indices);
    let mut detach: Vec<(usize, u32)> = Vec::new();

    let mut run_start = 0;
    while run_start < incidence.len() {
        let mut run_end = run_start + 1;
        while run_end < incidence.len() && incidence[run_end].0 == incidence[run_start].0 {
            run_end += 1;
        }
        if run_end - run_start > 2 {
            report.split_nonmanifold_edges += 1;
            let (a, b) = incidence[run_start].0;
            let mut faces: Vec<(f64, usize)> = incidence[run_start..run_end]
                .iter()
                .map(|&(_, triangle)| (triangle_area_f64(mesh, triangle), triangle))
                .collect();
            faces.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
            // One new end is enough to leave the edge. It goes to the end whose other side
            // of the face is shared by fewer faces, so the neighbours stay attached.
            let shared = |one: u32, other: u32| {
                let edge = (one.min(other), one.max(other));
                incidence.partition_point(|entry| entry.0 <= edge)
                    - incidence.partition_point(|entry| entry.0 < edge)
            };
            for &(_, triangle) in &faces[2..] {
                let third = mesh.indices[triangle * 3..triangle * 3 + 3]
                    .iter()
                    .copied()
                    .find(|&vertex| vertex != a && vertex != b);
                let end = match third {
                    Some(third) if shared(b, third) < shared(a, third) => b,
                    _ => a,
                };
                detach.push((triangle, end));
            }
        }
        run_start = run_end;
    }
    if detach.is_empty() {
        return Ok(());
    }
    detach.sort_unstable();
    detach.dedup();

    let snapshot = mesh.indices.clone();
    for &(triangle, vertex) in &detach {
        let duplicate = push_duplicate_vertex(mesh, vertex)?;
        let base = triangle * 3;
        for (slot, &original) in mesh.indices[base..base + 3]
            .iter_mut()
            .zip(&snapshot[base..base + 3])
        {
            if original == vertex {
                *slot = duplicate;
            }
        }
    }
    Ok(())
}

/// Split each vertex's faces into edge-connected fans; the original keeps the lowest-indexed face.
pub(super) fn split_bowties(
    mesh: &mut MeshEditBuffers,
    report: &mut RepairReport,
) -> Result<(), MeshEditError> {
    let mut incidence: Vec<(u32, usize)> = Vec::with_capacity(mesh.indices.len());
    for (triangle, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        for &vertex in tri {
            incidence.push((vertex, triangle));
        }
    }
    incidence.sort_unstable();

    let mut run_start = 0;
    while run_start < incidence.len() {
        let vertex = incidence[run_start].0;
        let mut run_end = run_start + 1;
        while run_end < incidence.len() && incidence[run_end].0 == vertex {
            run_end += 1;
        }
        if run_end - run_start >= 2 {
            let faces: Vec<usize> = incidence[run_start..run_end]
                .iter()
                .map(|&(_, triangle)| triangle)
                .collect();
            if split_vertex_fans(mesh, vertex, &faces)? {
                report.split_bowtie_vertices += 1;
            }
        }
        run_start = run_end;
    }
    Ok(())
}
