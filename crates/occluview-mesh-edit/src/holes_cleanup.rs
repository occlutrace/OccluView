//! Rim pre-cleaning: heal the cut line before the hole-fill walk.
//!
//! Drops dangling needle/lone triangles to a fixpoint and welds near-coincident
//! boundary vertices, so a jagged lasso cut leaves rims a cap can complete.
//! Topology only: no vertex payload changes. Opt-in through
//! `MeshEditOptions::heal_boundary_rims`, and the repair pipeline leaves it off.
//! Deterministic: sorted scans, so hash order cannot change the output.

use std::collections::HashMap;

use glam::Vec3;

use super::{FaceSelection, MeshEditBuffers};

/// A triangle with exactly two boundary edges is removed as a needle when its
/// shortest altitude is below this fraction (0.02) of its longest edge.
const NEEDLE_ALTITUDE_FRACTION: f32 = 0.02;

/// Boundary vertices closer than this fraction (0.05) of the median boundary
/// edge length are welded to one id, so only coincident seam copies merge.
const RIM_WELD_FRACTION: f32 = 0.05;

/// Outcome of [`heal_boundary_rims`]: the healed buffers plus the per-original
/// triangle keep-mask (so what is known per face can follow the survivors)
/// and the count of healed defects for the report.
pub(crate) struct RimHealOutcome {
    /// Healed mesh (fewer triangles, possibly fewer distinct vertex ids).
    pub(crate) mesh: MeshEditBuffers,
    /// `true` for each original triangle that survived, in original order.
    pub(crate) keep: Vec<bool>,
    /// Dangling needle/lone triangles removed, plus boundary vertices welded.
    pub(crate) healed: usize,
}

/// Heal dangling needle/lone triangles and near-coincident boundary vertices.
/// With `selection` only marked faces may be removed, and vertices of unmarked
/// surviving faces are protected from welding. Returns `None` when nothing was
/// healed (the caller's mesh passes through byte-for-byte unchanged), else the
/// cleaned buffers, the keep-mask over the input triangles, and the defect
/// count. Vertex indices must be validated by the caller.
pub(crate) fn heal_boundary_rims(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
) -> Option<RimHealOutcome> {
    let triangle_count = mesh.triangle_count();
    if triangle_count == 0 {
        return None;
    }

    // Phase 1: iteratively drop dangling needle/lone triangles to a fixpoint.
    // Each triangle can be removed at most once, so `triangle_count` rounds
    // clears the mesh; the extra round observes the empty fixpoint.
    let mut alive = vec![true; triangle_count];
    let mut removed_triangles = 0_usize;
    let mut rounds = 0_usize;
    loop {
        rounds += 1;
        if rounds > triangle_count + 1 {
            break;
        }
        let doomed = dangling_triangles(mesh, &alive)
            .into_iter()
            .filter(|&triangle| selection.is_none_or(|mask| mask.as_slice()[triangle]))
            .collect::<Vec<_>>();
        if doomed.is_empty() {
            break;
        }
        for triangle in doomed {
            alive[triangle] = false;
            removed_triangles += 1;
        }
    }

    // Phase 2: weld near-duplicate boundary vertices among the survivors.
    let (vertex_remap, welded) = weld_boundary_vertices(mesh, &alive, selection);

    let healed = removed_triangles + welded;
    if healed == 0 {
        return None;
    }

    // Rebuild survivor indices, applying the weld remap, dropping any triangle
    // that the weld collapsed to a degenerate (two ids equal).
    let mut indices: Vec<u32> = Vec::with_capacity(mesh.indices.len());
    let mut keep = vec![false; triangle_count];
    for (triangle, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        if !alive[triangle] {
            continue;
        }
        let a = vertex_remap[tri[0] as usize];
        let b = vertex_remap[tri[1] as usize];
        let c = vertex_remap[tri[2] as usize];
        if (a == b || b == c || c == a) && selection.is_none_or(|mask| mask.as_slice()[triangle]) {
            // Weld collapsed this face; drop it when it is selected. It adds
            // nothing to the healed count.
            continue;
        }
        keep[triangle] = true;
        indices.push(a);
        indices.push(b);
        indices.push(c);
    }

    Some(RimHealOutcome {
        mesh: MeshEditBuffers {
            vertices: mesh.vertices.clone(),
            indices,
            topology: mesh.topology,
        },
        keep,
        healed,
    })
}

/// Directed edges of the alive triangles. A directed edge whose reverse is
/// absent from the set is a boundary half-edge.
fn directed_edges(
    mesh: &MeshEditBuffers,
    alive: &[bool],
) -> std::collections::HashSet<(u32, u32)> {
    let mut directed: std::collections::HashSet<(u32, u32)> =
        std::collections::HashSet::with_capacity(mesh.indices.len());
    for (triangle, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        if !alive[triangle] {
            continue;
        }
        directed.insert((tri[0], tri[1]));
        directed.insert((tri[1], tri[2]));
        directed.insert((tri[2], tri[0]));
    }
    directed
}

/// Alive triangles that are debris: isolated (three boundary edges) or a needle
/// with two boundary edges and a near-zero shortest altitude. Ascending order.
fn dangling_triangles(mesh: &MeshEditBuffers, alive: &[bool]) -> Vec<usize> {
    let directed = directed_edges(mesh, alive);
    let is_boundary = |a: u32, b: u32| !directed.contains(&(b, a));

    let mut doomed = Vec::new();
    for (triangle, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        if !alive[triangle] {
            continue;
        }
        let edges = [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])];
        let boundary_edges = edges.iter().filter(|&&(a, b)| is_boundary(a, b)).count();
        if boundary_edges >= 3 {
            // Isolated triangle: no watertight cap exists (its only cover is
            // its own reverse twin). Always debris.
            doomed.push(triangle);
        } else if boundary_edges == 2 && is_needle(mesh, tri) {
            // Sliver dangling off the rim by a single shared edge.
            doomed.push(triangle);
        }
    }
    doomed
}

/// Whether a triangle is a needle sliver: its shortest altitude is a tiny
/// fraction of its longest edge (equivalently, near-zero area for its extent).
fn is_needle(mesh: &MeshEditBuffers, tri: &[u32]) -> bool {
    let p: [Vec3; 3] = [
        Vec3::from_array(mesh.vertices[tri[0] as usize].position),
        Vec3::from_array(mesh.vertices[tri[1] as usize].position),
        Vec3::from_array(mesh.vertices[tri[2] as usize].position),
    ];
    let longest = (p[1] - p[0])
        .length()
        .max((p[2] - p[1]).length())
        .max((p[0] - p[2]).length());
    if longest.is_finite() && longest > 0.0 {
        let area = (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
        let shortest_altitude = 2.0 * area / longest;
        shortest_altitude < NEEDLE_ALTITUDE_FRACTION * longest
    } else {
        true // Zero-extent / non-finite debris.
    }
}

/// Weld near-coincident boundary vertices to the lowest id of their cluster.
/// Returns `old id -> canonical id` over every vertex and the number merged
/// away; non-boundary vertices map to themselves. Deterministic: quantized grid,
/// ascending ids, lowest id wins.
fn weld_boundary_vertices(
    mesh: &MeshEditBuffers,
    alive: &[bool],
    selection: Option<&FaceSelection>,
) -> (Vec<u32>, usize) {
    let vertex_count = mesh.vertices.len();
    // Identity remap over vertex ids (all referenced ids fit u32 by validation).
    let identity = || -> Vec<u32> {
        (0..vertex_count)
            .map(|i| u32::try_from(i).unwrap_or(u32::MAX))
            .collect()
    };
    let mut remap: Vec<u32> = identity();

    // Boundary vertices of the alive sub-mesh, and the median boundary edge
    // length that sets the weld tolerance.
    let directed = directed_edges(mesh, alive);
    let mut boundary: Vec<u32> = Vec::new();
    let mut seen = vec![false; vertex_count];
    let mut edge_lengths: Vec<f32> = Vec::new();
    for &(a, b) in &directed {
        if directed.contains(&(b, a)) {
            continue;
        }
        for v in [a, b] {
            if !seen[v as usize] {
                seen[v as usize] = true;
                boundary.push(v);
            }
        }
        let pa = Vec3::from_array(mesh.vertices[a as usize].position);
        let pb = Vec3::from_array(mesh.vertices[b as usize].position);
        edge_lengths.push((pb - pa).length());
    }
    if boundary.len() < 2 || edge_lengths.is_empty() {
        return (remap, 0);
    }
    if let Some(selection) = selection {
        let mut protected = vec![false; vertex_count];
        for (triangle, face) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            if alive[triangle] && !selection.as_slice()[triangle] {
                for &vertex in face {
                    protected[vertex as usize] = true;
                }
            }
        }
        boundary.retain(|&vertex| !protected[vertex as usize]);
    }
    boundary.sort_unstable();
    edge_lengths.sort_by(|l, r| l.partial_cmp(r).unwrap_or(std::cmp::Ordering::Equal));
    let median = edge_lengths[edge_lengths.len() / 2];
    let tol = median * RIM_WELD_FRACTION;
    if !tol.is_finite() || tol <= 0.0 {
        return (remap, 0);
    }

    // Bucket boundary vertices on a grid of side `tol`: only same or adjacent
    // cells can be within tolerance.
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    for &v in &boundary {
        let p = Vec3::from_array(mesh.vertices[v as usize].position);
        grid.entry(grid_cell(p, tol)).or_default().push(v);
    }

    // Union-find over boundary vertices.
    let mut parent: Vec<u32> = identity();
    let tol_sq = tol * tol;
    for &v in &boundary {
        let pv = Vec3::from_array(mesh.vertices[v as usize].position);
        let base = grid_cell(pv, tol);
        for dx in -1..=1 {
            let Some(x) = base[0].checked_add(dx) else {
                continue;
            };
            for dy in -1..=1 {
                let Some(y) = base[1].checked_add(dy) else {
                    continue;
                };
                for dz in -1..=1 {
                    let Some(z) = base[2].checked_add(dz) else {
                        continue;
                    };
                    let key = [x, y, z];
                    let Some(members) = grid.get(&key) else {
                        continue;
                    };
                    for &w in members {
                        if w <= v {
                            continue;
                        }
                        let pw = Vec3::from_array(mesh.vertices[w as usize].position);
                        // Attribute-distinct coincident copies (a color/uv
                        // seam) fuse: the slit is an index-space boundary that
                        // would give the filler two phantom rims, at the cost of
                        // a one-vertex-wide color blend along healed rims only.
                        if (pw - pv).length_squared() <= tol_sq {
                            uf_union(&mut parent, v, w);
                        }
                    }
                }
            }
        }
    }

    // Canonicalize each vertex to its cluster's lowest id.
    let mut welded = 0_usize;
    for &v in &boundary {
        let root = uf_find(&mut parent, v);
        if root != v {
            remap[v as usize] = root;
            welded += 1;
        }
    }
    (remap, welded)
}

/// Integer grid cell of a position at side `tol`. Distant coordinates saturate
/// at the integer limits; neighbor traversal checks additions at those limits.
#[allow(clippy::cast_possible_truncation)]
fn grid_cell(p: Vec3, tol: f32) -> [i64; 3] {
    [
        (p.x / tol).floor() as i64,
        (p.y / tol).floor() as i64,
        (p.z / tol).floor() as i64,
    ]
}

fn uf_find(parent: &mut [u32], mut node: u32) -> u32 {
    while parent[node as usize] != node {
        parent[node as usize] = parent[parent[node as usize] as usize];
        node = parent[node as usize];
    }
    node
}

fn uf_union(parent: &mut [u32], a: u32, b: u32) {
    let ra = uf_find(parent, a);
    let rb = uf_find(parent, b);
    if ra != rb {
        let (low, high) = (ra.min(rb), ra.max(rb));
        parent[high as usize] = low;
    }
}
