//! Rim pre-cleaning: heal the cut line before the hole-fill walk. Drops
//! dangling needle/lone triangles and welds near-coincident boundary vertices.
//! Opt-in through `MeshEditOptions::heal_boundary_rims`; topology only.

use std::collections::HashMap;

use glam::Vec3;

use super::{FaceSelection, MeshEditBuffers};

/// Needle threshold on the ratio of shortest altitude to longest edge.
const NEEDLE_ALTITUDE_FRACTION: f32 = 0.02;

/// Weld tolerance as a fraction of the median boundary edge length.
const RIM_WELD_FRACTION: f32 = 0.05;

/// Healed buffers, the per-original-triangle keep mask, and the defect count.
pub(crate) struct RimHealOutcome {
    pub(crate) mesh: MeshEditBuffers,
    /// `true` for each original triangle that survived, in original order.
    pub(crate) keep: Vec<bool>,
    /// Removed triangles plus welded vertices.
    pub(crate) healed: usize,
}

/// Heal dangling needle/lone triangles and near-coincident boundary vertices.
/// With `selection` only marked faces may be removed; vertices of unmarked
/// surviving faces are protected. Returns `None` when nothing was healed.
pub(crate) fn heal_boundary_rims(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
) -> Option<RimHealOutcome> {
    let triangle_count = mesh.triangle_count();
    if triangle_count == 0 {
        return None;
    }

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

    let (vertex_remap, welded) = weld_boundary_vertices(mesh, &alive, selection);

    let healed = removed_triangles + welded;
    if healed == 0 {
        return None;
    }

    // Rebuild survivor indices, dropping any triangle the weld collapsed.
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
            // Weld collapsed this selected face; it adds nothing to `healed`.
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

/// Directed edges of the alive triangles; a missing reverse is a boundary
/// half-edge.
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

/// Alive debris triangles: isolated, or a needle with two boundary edges.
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
            // An isolated triangle has no cover but its own reverse twin.
            doomed.push(triangle);
        } else if boundary_edges == 2 && is_needle(mesh, tri) {
            doomed.push(triangle);
        }
    }
    doomed
}

/// Whether a triangle is a needle: a tiny shortest altitude for its extent.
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
/// Returns `old id -> canonical id` and the number merged away.
fn weld_boundary_vertices(
    mesh: &MeshEditBuffers,
    alive: &[bool],
    selection: Option<&FaceSelection>,
) -> (Vec<u32>, usize) {
    let vertex_count = mesh.vertices.len();
    // All referenced ids fit u32 by validation.
    let identity = || -> Vec<u32> {
        (0..vertex_count)
            .map(|i| u32::try_from(i).unwrap_or(u32::MAX))
            .collect()
    };
    let mut remap: Vec<u32> = identity();

    // Boundary vertices of the alive sub-mesh, and their edge lengths.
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

    // Only same or adjacent cells can be within `tol`.
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    for &v in &boundary {
        let p = Vec3::from_array(mesh.vertices[v as usize].position);
        grid.entry(grid_cell(p, tol)).or_default().push(v);
    }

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
                        // Coincident seam copies fuse, giving the filler one
                        // rim instead of two.
                        if (pw - pv).length_squared() <= tol_sq {
                            uf_union(&mut parent, v, w);
                        }
                    }
                }
            }
        }
    }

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

/// Integer grid cell of a position at side `tol`; distant coordinates saturate.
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
