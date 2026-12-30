//! Drop degenerate triangles and duplicate faces.

use super::{RepairReport, position_f64};
use crate::MeshEditBuffers;
use crate::topology::seams::Surface;

const DEGENERATE_HEIGHT_RATIO: f64 = 1e-5;

pub(super) fn remove_triangles(surface: &mut Surface, report: &mut RepairReport) {
    let mesh = &surface.mesh;
    let keep: Vec<bool> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| !is_degenerate_triangle(mesh, tri))
        .collect();
    let removed = keep.iter().filter(|&&kept| !kept).count();
    if removed > 0 {
        surface.retain_triangles(&keep);
        report.removed_degenerate_triangles += removed;
    }
}

fn is_degenerate_triangle(mesh: &MeshEditBuffers, tri: &[u32]) -> bool {
    if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
        return true;
    }
    let a = position_f64(mesh, tri[0]);
    let b = position_f64(mesh, tri[1]);
    let c = position_f64(mesh, tri[2]);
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

/// Drop duplicate faces by sorted index triple; the lowest triangle index survives.
pub(super) fn remove_duplicates(surface: &mut Surface, report: &mut RepairReport) {
    let mesh = &surface.mesh;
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

    let mut keep = vec![true; triangle_count];
    let mut removed = 0_usize;
    for pair in keyed.windows(2) {
        if pair[0].0 == pair[1].0 {
            keep[pair[1].1] = false;
            removed += 1;
        }
    }
    if removed == 0 {
        return;
    }

    surface.retain_triangles(&keep);
    report.removed_duplicate_triangles += removed;
}
