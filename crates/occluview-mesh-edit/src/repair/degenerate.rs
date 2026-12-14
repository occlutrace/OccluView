//! Removal of degenerate triangles and duplicate faces.

use super::RepairReport;
use crate::MeshEditBuffers;

/// Degenerate if the triangle's height over its longest edge is at most this fraction of it.
const DEGENERATE_HEIGHT_RATIO: f64 = 1e-5;

/// Drop triangles with a repeated index or a height of at most
/// `DEGENERATE_HEIGHT_RATIO` of the longest edge.
pub(super) fn remove_triangles(mesh: &mut MeshEditBuffers, report: &mut RepairReport) {
    let mut kept = Vec::with_capacity(mesh.indices.len());
    let mut removed = 0_usize;
    for tri in mesh.indices.as_chunks::<3>().0 {
        if is_degenerate_triangle(mesh, tri) {
            removed += 1;
        } else {
            kept.extend_from_slice(tri);
        }
    }
    if removed > 0 {
        mesh.indices = kept;
        report.removed_degenerate_triangles += removed;
    }
}

fn is_degenerate_triangle(mesh: &MeshEditBuffers, tri: &[u32]) -> bool {
    if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
        return true;
    }
    let a = super::position_f64(mesh, tri[0]);
    let b = super::position_f64(mesh, tri[1]);
    let c = super::position_f64(mesh, tri[2]);
    let longest_sq = (b - a)
        .length_squared()
        .max((c - a).length_squared())
        .max((c - b).length_squared());
    if longest_sq <= 0.0 {
        return true;
    }
    let cross_sq = (b - a).cross(c - a).length_squared();
    cross_sq <= (DEGENERATE_HEIGHT_RATIO * longest_sq).powi(2)
}

/// Drop duplicate faces by sorted index triple; the lowest triangle index of each group
/// survives.
pub(super) fn remove_duplicates(mesh: &mut MeshEditBuffers, report: &mut RepairReport) {
    let triangle_count = mesh.triangle_count();
    if triangle_count < 2 {
        return;
    }

    let mut keyed: Vec<([u32; 3], usize)> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .map(|(triangle, tri)| {
            let mut key = [tri[0], tri[1], tri[2]];
            key.sort_unstable();
            (key, triangle)
        })
        .collect();
    keyed.sort_unstable();

    let mut remove = vec![false; triangle_count];
    let mut removed = 0_usize;
    for pair in keyed.windows(2) {
        if pair[0].0 == pair[1].0 {
            remove[pair[1].1] = true;
            removed += 1;
        }
    }
    if removed == 0 {
        return;
    }

    let mut kept = Vec::with_capacity((triangle_count - removed) * 3);
    for (triangle, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        if !remove[triangle] {
            kept.extend_from_slice(tri);
        }
    }
    mesh.indices = kept;
    report.removed_duplicate_triangles += removed;
}
