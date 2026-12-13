//! Fill gating: loop collection (with pinch-merge splitting), the scan-border
//! guard, size caps, and whether a mark holds a rim.

use std::collections::{HashMap, HashSet};

use glam::Vec3;

use super::holes_region::MarkedFaces;
use super::holes_walk::{
    split_loop_at_coincident_positions, vertex_position, walk_boundary_loop, BoundaryNextMap,
    DirectedEdgeOwners, BoundaryWalk,
};
use super::{MeshEditBuffers, MeshEditError, MeshEditOptions};
use crate::holes::{FillLoopStats, CLOSE_HOLES_EDGE_CEILING};

/// Border guard: a rim must reach this fraction of the largest rim's
/// perimeter to count as scan border.
const BORDER_RIM_RATIO: f64 = 0.5;

/// Border guard: a rim must additionally reach this fraction of the referenced
/// bounding-box diagonal: a small absolute rim is a hole, never a border, even
/// when it happens to be the largest one (closed mesh with pinholes).
const BORDER_BBOX_FRACTION: f64 = 0.5;

/// Border guard, sole-rim case: with one rim the ratio test is vacuous, so
/// the diagonal anchor alone decides. Half the diagonal is too eager: a molar
/// socket is 25-35 mm of perimeter on a 65-75 mm arch, far below the full
/// diagonal, while an open-sheet border runs close to the model's extent.
/// Requiring the full diagonal keeps that border out and lets a socket close.
const SOLE_RIM_BBOX_FRACTION: f64 = 1.0;

/// What a mark says about the vertices of the region cut out around it.
pub(super) struct MarkedCorners {
    /// Corners of marked faces: damage is reported where the operator pointed.
    pub(super) marked_corners: Vec<bool>,
    /// Corners of the faces at the region's edge. The surface goes on past
    /// them, so a chain of boundary edges cannot be followed any further there.
    pub(super) edge_corners: Vec<bool>,
}

/// Walk boundary chains into loops, split pinch loops at coincident positions,
/// and pair each loop with its perimeter in mm. Open chains are tallied in
/// `stats` as damage or partial, and too-short chains as damage. With `marked`,
/// a chain counts as damage only when it starts on a marked corner and stays
/// inside the region. One that reaches the region's edge is a rim the mark
/// touches, counted in `skipped_partial`.
pub(super) fn collect_boundary_loops(
    mesh: &MeshEditBuffers,
    next_boundary_vertex: &BoundaryNextMap,
    boundary_starts: &[usize],
    marked: Option<&MarkedCorners>,
    stats: &mut FillLoopStats,
) -> Result<Vec<(Vec<usize>, f64)>, MeshEditError> {
    let flagged = |flags: &[bool], vertex: usize| flags.get(vertex).copied().unwrap_or(false);
    let mut visited = HashSet::new();
    // Rims that run to the region's edge: for each vertex of one, which rim,
    // and per rim whether it has been counted as partly marked. A rim is
    // walked in stretches, the one that reaches the edge first and the ones
    // behind it as they run into it.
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
                    // Non-simple / numerically stalled chain: not a fillable
                    // loop.
                    stats.skipped_degenerate += 1;
                }
                continue;
            }
        };
        if boundary_loop.len() < 3 {
            stats.skipped_degenerate += usize::from(pointed_at);
            continue;
        }
        // A hole pinched onto the border (or onto another hole) walks as one
        // merged loop through duplicated junction copies; split it back into
        // the operator-visible sub-loops so a small hole at the scan edge is
        // never mistaken for the border itself.
        for part in split_loop_at_coincident_positions(mesh, boundary_loop) {
            let perimeter = rim_perimeter_mm(mesh, &part)?;
            loops.push((part, perimeter));
        }
    }
    Ok(loops)
}

/// Perimeter at or above which a rim is the scan's outer border: at least
/// [`BORDER_RIM_RATIO`] of the largest rim's perimeter and
/// [`BORDER_BBOX_FRACTION`] of the referenced bbox diagonal, or
/// [`SOLE_RIM_BBOX_FRACTION`] of it when there is one rim.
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

/// Diagonal of the bounding box of referenced vertices (unreferenced debris
/// must not inflate the border guard's absolute anchor).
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

/// Whether a rim is too large to cap under the effective size policy: the edge
/// ceiling (lifted for selection-scoped intent) always applies, as does an
/// explicitly supplied mm perimeter restraint.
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

/// What a mark has of a rim.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum RimHold {
    /// The mark holds the rim: it closes.
    Held,
    /// The mark touches the rim without holding it.
    Partial,
    /// No face of the rim is marked.
    Untouched,
}

/// Whether the mark holds a rim: at least half its rim edges are owned by
/// marked faces (`2 * marked >= loop_len`, a tooth face can own two), and every
/// owning face lies inside the mark's box.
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
        // The zero-length edge between the two copies of a split junction has
        // no face; it counts toward the rim's length and is never marked.
        let Some(owner) = owner_by_edge.owner(a, b) else {
            continue;
        };
        marked += usize::from(mark.is_marked(owner));
        out_of_reach |= !mark.is_inside(owner);
    }
    if marked == 0 {
        RimHold::Untouched
    // `marked / loop_len >= 0.5`, done in integers to stay exact.
    } else if out_of_reach || 2 * marked < loop_len {
        RimHold::Partial
    } else {
        RimHold::Held
    }
}

/// Sum of a rim's edge lengths, widened to `f64` for a stable mm comparison.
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

/// Refuse a triangle soup whose corners are not shared: there every triangle is
/// its own three-edge rim and the duplicate check is quadratic, so a large soup
/// never finishes. Below `SOUP_MIN_TRIANGLES` soups fill directly; above, the
/// test asks the post-weld mesh whether indices share vertices. The heal flag is
/// no substitute: healing welds by full payload, so corners differing in colour
/// or UV merge nothing and every triangle would be deleted as an isolated nick.
/// Vertex or index lengths cannot see a weld (`weld_soup_topology` remaps only
/// indices); counting distinct referenced vertices settles it in one pass.
pub(super) fn ensure_weldable_soup(mesh: &MeshEditBuffers) -> Result<(), MeshEditError> {
    let triangles = mesh.triangle_count();
    /// Small soups fill directly; the quadratic pass is only tolerated below
    /// this triangle count.
    const SOUP_MIN_TRIANGLES: usize = 20_000;

    if triangles < SOUP_MIN_TRIANGLES {
        return Ok(());
    }
    // Refuse when the mesh references at least half as many distinct vertices as
    // it has corners (1.5 per triangle): a welded surface is near 0.5 and a soup
    // is 3.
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
