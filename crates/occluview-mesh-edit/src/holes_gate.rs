//! Fill gating: loop collection with pinch splitting, the scan-border guard, size caps,
//! rim ownership, and the triangle-soup guard.

use std::collections::{HashMap, HashSet};

use glam::Vec3;

use super::holes_region::MarkedFaces;
use super::holes_walk::{
    split_loop_at_coincident_positions, walk_boundary_loop, BoundaryNextMap, DirectedEdgeOwners,
    BoundaryWalk,
};
use super::{MeshEditBuffers, MeshEditError, MeshEditOptions};
use crate::holes::{FillLoopStats, CLOSE_HOLES_EDGE_CEILING};
use crate::holes_earclip::vertex_position;

/// A rim must reach this share of the largest rim's perimeter to count as border.
const BORDER_RIM_RATIO: f64 = 0.5;

/// Share of the bbox diagonal a border rim must also reach.
const BORDER_BBOX_FRACTION: f64 = 0.5;

/// With one rim, the diagonal test alone decides.
const SOLE_RIM_BBOX_FRACTION: f64 = 1.0;

/// Per-vertex flags for the marked faces and for faces at the region edge.
pub(super) struct MarkedCorners {
    pub(super) marked_corners: Vec<bool>,
    pub(super) edge_corners: Vec<bool>,
}

/// Walk boundary chains into loops with perimeters in mm, splitting pinch loops.
pub(super) fn collect_boundary_loops(
    mesh: &MeshEditBuffers,
    next_boundary_vertex: &BoundaryNextMap,
    boundary_starts: &[usize],
    marked: Option<&MarkedCorners>,
    stats: &mut FillLoopStats,
) -> Result<Vec<(Vec<usize>, f64)>, MeshEditError> {
    let flagged = |flags: &[bool], vertex: usize| flags.get(vertex).copied().unwrap_or(false);
    let mut visited = HashSet::new();
    let mut rim_for_vertex: HashMap<usize, usize> = HashMap::new();
    let mut rim_counted: Vec<bool> = Vec::new();
    let mut loops: Vec<(Vec<usize>, f64)> = Vec::new();
    for &start in boundary_starts {
        if visited.contains(&start) {
            continue;
        }
        let pointed_at = marked.is_none_or(|marked| flagged(&marked.marked_corners, start));
        let boundary_loop = match walk_boundary_loop(
            start,
            next_boundary_vertex,
            mesh.vertices.len(),
            &mut visited,
        ) {
            BoundaryWalk::Rim(boundary_loop) => boundary_loop,
            BoundaryWalk::Open { path, stopped_at } => {
                let at_edge =
                    marked.is_some_and(|marked| flagged(&marked.edge_corners, stopped_at));
                // Chains that end on a vertex already mapped to a rim share that rim's
                // slot, so the partial rim is counted once however many chains reach it.
                let rim_slot = match rim_for_vertex.get(&stopped_at) {
                    Some(&rim_slot) => Some(rim_slot),
                    None if at_edge => {
                        rim_counted.push(false);
                        Some(rim_counted.len() - 1)
                    }
                    None => None,
                };
                if let Some(rim_slot) = rim_slot {
                    let touched = marked.is_some_and(|marked| {
                        path.iter()
                            .any(|&vertex| flagged(&marked.marked_corners, vertex))
                    });
                    if touched && !std::mem::replace(&mut rim_counted[rim_slot], true) {
                        stats.skipped_partial += 1;
                    }
                    rim_for_vertex.extend(path.into_iter().map(|vertex| (vertex, rim_slot)));
                } else if pointed_at {
                    stats.skipped_degenerate += 1;
                }
                continue;
            }
        };
        if boundary_loop.len() < 3 {
            stats.skipped_degenerate += usize::from(pointed_at);
            continue;
        }
        // A pinched loop merges with the border; split it.
        for part in split_loop_at_coincident_positions(mesh, boundary_loop) {
            let perimeter = rim_perimeter_mm(mesh, &part)?;
            loops.push((part, perimeter));
        }
    }
    Ok(loops)
}

/// Perimeter at or above which a rim counts as the scan border.
pub(super) fn border_perimeter_threshold(
    mesh: &MeshEditBuffers,
    loops: &[(Vec<usize>, f64)],
) -> f64 {
    let diagonal = f64::from(referenced_bbox_diagonal(mesh));
    if loops.len() <= 1 {
        return diagonal * SOLE_RIM_BBOX_FRACTION;
    }
    let largest = loops
        .iter()
        .map(|(_, perimeter)| *perimeter)
        .fold(0.0_f64, f64::max);
    (largest * BORDER_RIM_RATIO).max(diagonal * BORDER_BBOX_FRACTION)
}

fn referenced_bbox_diagonal(mesh: &MeshEditBuffers) -> f32 {
    let mut referenced = vec![false; mesh.vertices.len()];
    for &index in &mesh.indices {
        if let Some(slot) = referenced.get_mut(index as usize) {
            *slot = true;
        }
    }
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    let mut any = false;
    for (vertex, &used) in mesh.vertices.iter().zip(&referenced) {
        if used {
            let p = Vec3::from_array(vertex.position);
            lo = lo.min(p);
            hi = hi.max(p);
            any = true;
        }
    }
    if !any {
        return 0.0;
    }
    let diagonal = (hi - lo).length();
    if diagonal.is_finite() {
        diagonal
    } else {
        0.0
    }
}

/// Whether a rim is over the edge cap or the optional perimeter cap. With a selection
/// the edge cap is at least `CLOSE_HOLES_EDGE_CEILING`.
pub(super) fn rim_exceeds_size_cap(
    boundary_loop: &[usize],
    perimeter_mm: f64,
    has_selection: bool,
    options: MeshEditOptions,
) -> bool {
    let edge_cap = if has_selection {
        options.max_boundary_loop.max(CLOSE_HOLES_EDGE_CEILING)
    } else {
        options.max_boundary_loop
    };
    if boundary_loop.len() > edge_cap {
        return true;
    }
    options
        .max_rim_perimeter_mm
        .is_some_and(|limit_mm| perimeter_mm > f64::from(limit_mm))
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum RimHold {
    Held,
    Partial,
    Untouched,
}

/// Whether the mark holds a rim: half its edges marked and every owner inside.
pub(super) fn rim_hold(
    boundary_loop: &[usize],
    owner_by_edge: &DirectedEdgeOwners,
    mark: &MarkedFaces,
) -> RimHold {
    let loop_len = boundary_loop.len();
    let (mut marked, mut out_of_reach) = (0_usize, false);
    for index in 0..loop_len {
        let a = boundary_loop[index];
        let b = boundary_loop[(index + 1) % loop_len];
        let Some(owner) = owner_by_edge.owner(a, b) else {
            continue;
        };
        marked += usize::from(mark.is_marked(owner));
        out_of_reach |= !mark.is_inside(owner);
    }
    if marked == 0 {
        RimHold::Untouched
    // `marked / loop_len >= 0.5`, in integers to stay exact.
    } else if out_of_reach || 2 * marked < loop_len {
        RimHold::Partial
    } else {
        RimHold::Held
    }
}

fn rim_perimeter_mm(mesh: &MeshEditBuffers, boundary_loop: &[usize]) -> Result<f64, MeshEditError> {
    let loop_len = boundary_loop.len();
    let mut perimeter = 0.0_f64;
    for index in 0..loop_len {
        let current = vertex_position(mesh, boundary_loop[index])?;
        let next = vertex_position(mesh, boundary_loop[(index + 1) % loop_len])?;
        perimeter += f64::from((current - next).length());
    }
    Ok(perimeter)
}

/// Refuse a large triangle soup whose corners are not shared: filling it is quadratic.
pub(super) fn ensure_weldable_soup(mesh: &MeshEditBuffers) -> Result<(), MeshEditError> {
    let triangles = mesh.triangle_count();
    const SOUP_MIN_TRIANGLES: usize = 20_000;

    if triangles < SOUP_MIN_TRIANGLES {
        return Ok(());
    }
    let mut seen = vec![false; mesh.vertices.len()];
    let mut distinct = 0usize;
    for &index in &mesh.indices {
        let Some(flag) = seen.get_mut(index as usize) else {
            continue;
        };
        if !*flag {
            *flag = true;
            distinct += 1;
        }
    }
    if distinct.saturating_mul(2) < mesh.indices.len() {
        return Ok(());
    }
    Err(MeshEditError::InvalidOptions {
        reason: format!(
            "hole filling on {triangles} triangles whose corners are not shared is quadratic; \
             weld the soup first (coincident corners that differ in colour or UV cannot be \
             welded by position)"
        ),
    })
}
