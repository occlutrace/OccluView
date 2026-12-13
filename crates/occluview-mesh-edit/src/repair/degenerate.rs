//! Passes 2+3: degenerate triangles and duplicate faces.

use glam::DVec3;

use super::RepairReport;
use crate::{EditVertex, MeshEditBuffers};

/// A triangle is degenerate when its height over the longest edge is at most
/// this fraction of that edge (`|cross| <= DEGENERATE_SIN * longest_edge^2`).
/// Dimensionless and scale-free, so fine scans keep healthy small triangles.
const DEGENERATE_HEIGHT_RATIO: f64 = 1e-5;

/// Pass 2: drop triangles with repeated indices (post-weld) or relatively
/// zero area.
pub(super) fn remove_triangles(mesh: &mut MeshEditBuffers, report: &mut RepairReport) {
    let mut kept = Vec::with_capacity(mesh.indices.len());
    let mut removed = 0_usize;
    for tri in mesh.indices.as_chunks::<3>().0 {
        if is_degenerate_triangle(&mesh.vertices, tri) {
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

fn is_degenerate_triangle(vertices: &[EditVertex], tri: &[u32]) -> bool {
    if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
        return true;
    }
    let a = position_f64(vertices, tri[0]);
    let b = position_f64(vertices, tri[1]);
    let c = position_f64(vertices, tri[2]);
    let longest_sq = (b - a)
        .length_squared()
        .max((c - a).length_squared())
        .max((c - b).length_squared());
    if longest_sq <= 0.0 {
        // All three positions coincide (distinct only in attributes).
        return true;
    }
    let cross_sq = (b - a).cross(c - a).length_squared();
    cross_sq <= (DEGENERATE_HEIGHT_RATIO * longest_sq).powi(2)
}

fn position_f64(vertices: &[EditVertex], index: u32) -> DVec3 {
    let p = vertices[index as usize].position;
    DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

/// Pass 3: drop duplicate faces. Faces are keyed by their sorted index triple,
/// so same- and opposite-winding duplicates collapse onto the lowest-index
/// occurrence.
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
