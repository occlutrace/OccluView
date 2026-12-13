use crate::numeric::basis_from_normal;
use crate::{MeshEditBuffers, MeshEditError};
use glam::Vec3;

/// Rims of at most this many edges use the quadratic ear-clip, which keeps
/// repair's default tiny-hole output exact; longer rims take the linked-ring,
/// reflex-aware clipper, which avoids O(n^2) full containment scans.
const MAX_SMALL_EARCLIP_EDGES: usize = 64;

/// Total reflex-list entries the large ear-clip may visit on one rim.
/// A clean dental rim of 20 000 edges uses a few million; a pathological
/// spiral or a self-intersecting projection would burn quadratic time, so it
/// is refused (deterministically) once the budget is spent.
const LARGE_EARCLIP_WORK_BUDGET: u64 = 50_000_000;

/// Planar ear-clip of one boundary loop, in local ring indices. The
/// [i0, i2, i1] emit order is the reverse twin of the surrounding side faces'
/// directed boundary edges (watertight winding by construction). An empty
/// result means the rim was refused: degenerate, stalled, or incomplete cap.
pub(crate) fn ear_clip_cap(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
) -> Result<Vec<[usize; 3]>, MeshEditError> {
    if boundary_loop.len() > MAX_SMALL_EARCLIP_EDGES {
        return ear_clip_cap_linked_ring(mesh, boundary_loop);
    }
    let loop_len = boundary_loop.len();

    let mut centroid = Vec3::ZERO;
    for &vertex_index in boundary_loop {
        centroid += vertex_position(mesh, vertex_index)?;
    }
    let loop_len_u16 = u16::try_from(loop_len).map_err(|_| MeshEditError::InvalidOptions {
        reason: format!(
            "boundary loop length {loop_len} exceeds the conservative hole-filling limit"
        ),
    })?;
    centroid /= f32::from(loop_len_u16);

    let mut normal = Vec3::ZERO;
    for index in 0..loop_len {
        let current = vertex_position(mesh, boundary_loop[index])?;
        let next = vertex_position(mesh, boundary_loop[(index + 1) % loop_len])?;
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }

    if !normal.is_finite() || normal.length_squared() <= f32::EPSILON {
        return Ok(Vec::new());
    }
    let normal = normal.normalize();
    let (u, v) = basis_from_normal(normal);

    let projected: Vec<[f32; 2]> = boundary_loop
        .iter()
        .map(|&vertex_index| {
            let relative = vertex_position(mesh, vertex_index).map(|position| position - centroid);
            relative.map(|relative| [relative.dot(u), relative.dot(v)])
        })
        .collect::<Result<_, _>>()?;

    let mut cap_triangles: Vec<[usize; 3]> = Vec::new();
    let mut ring: Vec<usize> = (0..loop_len).collect();
    let mut guard = 0;
    while ring.len() > 3 && guard < 10 * loop_len {
        guard += 1;
        let ring_len = ring.len();
        let mut clipped = false;
        for index in 0..ring_len {
            let i0 = ring[(index + ring_len - 1) % ring_len];
            let i1 = ring[index];
            let i2 = ring[(index + 1) % ring_len];
            if is_ear(&projected, &ring, i0, i1, i2) {
                cap_triangles.push([i0, i2, i1]);
                ring.remove(index);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if ring.len() == 3 {
        cap_triangles.push([ring[0], ring[2], ring[1]]);
    }

    // A simple polygon of N vertices triangulates to exactly N - 2 faces. If
    // ear-clipping stalled (self-intersecting / numerically degenerate rim),
    // the fan is incomplete: refuse it wholesale rather than emit a partial,
    // non-watertight cap. The caller records this as a skipped loop.
    if cap_triangles.len() != loop_len - 2 {
        return Ok(Vec::new());
    }
    Ok(cap_triangles)
}

/// Push `global` as a `u32` index, or fail with `MalformedMesh` when it
/// exceeds `u32::MAX`.
pub(crate) fn push_cap_index(
    new_indices: &mut Vec<u32>,
    global: usize,
) -> Result<(), MeshEditError> {
    new_indices.push(
        u32::try_from(global).map_err(|_| MeshEditError::MalformedMesh {
            reason: "boundary loop vertex index exceeds u32::MAX".to_string(),
        })?,
    );
    Ok(())
}

/// The position of `vertex_index`, or `MalformedMesh` when the index is out
/// of range.
pub(crate) fn vertex_position(
    mesh: &MeshEditBuffers,
    vertex_index: usize,
) -> Result<Vec3, MeshEditError> {
    mesh.vertices
        .get(vertex_index)
        .map(|vertex| Vec3::from_array(vertex.position))
        .ok_or_else(|| MeshEditError::MalformedMesh {
            reason: format!(
                "boundary loop vertex index {vertex_index} is out of range for vertex_count {}",
                mesh.vertices.len()
            ),
        })
}

/// Ear-clip for rims longer than [`MAX_SMALL_EARCLIP_EDGES`]. Same contract as
/// the small path (full `n - 2` fan or nothing, same winding) with a different
/// cost model: a doubly linked ring, and containment tested only against reflex
/// vertices (a vertex strictly inside a candidate ear is always reflex, and
/// clipping only shrinks interior angles). A full containment scan makes a
/// 20 000-edge rim take minutes. Rims past `u16::MAX` are refused as a skip, not
/// an error, so one absurd loop cannot abort the fill run.
fn ear_clip_cap_linked_ring(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
) -> Result<Vec<[usize; 3]>, MeshEditError> {
    let loop_len = boundary_loop.len();
    if u16::try_from(loop_len).is_err() {
        return Ok(Vec::new());
    }

    // Centroid in f64 (tens of thousands of f32 sums would drift).
    let mut centroid_sum = glam::DVec3::ZERO;
    for &vertex_index in boundary_loop {
        centroid_sum += vertex_position(mesh, vertex_index)?.as_dvec3();
    }
    let centroid = (centroid_sum / centroid_denominator(loop_len)).as_vec3();

    // Newell normal relative to the centroid (translation-invariant exactly;
    // centering avoids f32 cancellation for far-from-origin rims).
    let mut normal = Vec3::ZERO;
    for index in 0..loop_len {
        let current = vertex_position(mesh, boundary_loop[index])? - centroid;
        let next = vertex_position(mesh, boundary_loop[(index + 1) % loop_len])? - centroid;
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    if !normal.is_finite() || normal.length_squared() <= f32::EPSILON {
        return Ok(Vec::new());
    }
    let normal = normal.normalize();
    let (u, v) = basis_from_normal(normal);

    let projected: Vec<[f32; 2]> = boundary_loop
        .iter()
        .map(|&vertex_index| {
            let relative = vertex_position(mesh, vertex_index).map(|position| position - centroid);
            relative.map(|relative| [relative.dot(u), relative.dot(v)])
        })
        .collect::<Result<_, _>>()?;

    let mut ring = LinkedRing::new(loop_len);
    let mut reflex_list: Vec<usize> = Vec::new();
    let mut is_reflex = vec![false; loop_len];
    for (index, flag) in is_reflex.iter_mut().enumerate() {
        if cross_z(&projected, ring.prev[index], index, ring.next[index]) <= 0.0 {
            *flag = true;
            reflex_list.push(index);
        }
    }

    let mut cap_triangles: Vec<[usize; 3]> = Vec::with_capacity(loop_len - 2);
    let mut alive = loop_len;
    let mut current = 0_usize;
    // Global work bound (reflex-list entries): a clean rim needs a few
    // hundred per clip at most; a stalled rim (self-intersecting projection)
    // or a pathological spiral gives up deterministically and is refused
    // instead of running for minutes.
    let mut work_left = LARGE_EARCLIP_WORK_BUDGET;
    while alive > 3 {
        let mut scanned = 0_usize;
        let mut clipped = false;
        while scanned < alive && work_left > 0 {
            let i0 = ring.prev[current];
            let i2 = ring.next[current];
            if is_ear_reflex(
                &projected,
                &reflex_list,
                &ring,
                [i0, current, i2],
                &mut work_left,
            ) {
                cap_triangles.push([i0, i2, current]);
                ring.unlink(current);
                is_reflex[current] = false;
                alive -= 1;
                // Neighbors' interior angles only shrink: reflex may turn
                // convex, never the other way. Recheck both.
                for neighbor in [i0, i2] {
                    if is_reflex[neighbor]
                        && cross_z(
                            &projected,
                            ring.prev[neighbor],
                            neighbor,
                            ring.next[neighbor],
                        ) > 0.0
                    {
                        is_reflex[neighbor] = false;
                    }
                }
                reflex_list.retain(|&index| is_reflex[index]);
                // Balanced peeling: skip one vertex before the next clip.
                // Resuming at the neighbor would clip consecutive corners and
                // rebuild a fan of ~n near-parallel chords 1 rim-edge apart.
                // On a near-cocircular rim the Delaunay predicate ties (no
                // flips fix it up) and density refinement of parallel chords
                // explodes. Skipping alternates the clips so chord lengths
                // double per ring lap: a logarithmic, refinement-friendly cap.
                current = ring.next[i2];
                clipped = true;
                break;
            }
            current = i2;
            scanned += 1;
        }
        if !clipped {
            break;
        }
    }
    if alive == 3 {
        let i1 = current;
        let (i0, i2) = (ring.prev[i1], ring.next[i1]);
        cap_triangles.push([i0, i2, i1]);
    }

    if cap_triangles.len() != loop_len - 2 {
        return Ok(Vec::new());
    }
    Ok(cap_triangles)
}

/// Loop length as an exact f64 divisor (`loop_len` is already `<= u16::MAX`).
fn centroid_denominator(loop_len: usize) -> f64 {
    f64::from(u16::try_from(loop_len).unwrap_or(u16::MAX))
}

/// Doubly linked ring over `0..len` with O(1) unlink.
struct LinkedRing {
    prev: Vec<usize>,
    next: Vec<usize>,
}

impl LinkedRing {
    fn new(len: usize) -> Self {
        let prev = (0..len).map(|i| (i + len - 1) % len).collect();
        let next = (0..len).map(|i| (i + 1) % len).collect();
        Self { prev, next }
    }

    fn unlink(&mut self, index: usize) {
        let (p, n) = (self.prev[index], self.next[index]);
        self.next[p] = n;
        self.prev[n] = p;
    }
}

/// 2D winding cross product at `i1` (positive = convex for a CCW ring).
fn cross_z(projected: &[[f32; 2]], i0: usize, i1: usize, i2: usize) -> f32 {
    let a = projected[i0];
    let b = projected[i1];
    let c = projected[i2];
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Ear test against the reflex set only: a vertex strictly inside a candidate
/// ear of a simple polygon is reflex. Each visited reflex-list entry costs one
/// unit of `work_left`, even when skipped; on exhaustion the candidate is
/// rejected, which stalls the clip and refuses the rim.
fn is_ear_reflex(
    projected: &[[f32; 2]],
    reflex_list: &[usize],
    ring: &LinkedRing,
    corners: [usize; 3],
    work_left: &mut u64,
) -> bool {
    let [i0, i1, i2] = corners;
    if cross_z(projected, i0, i1, i2) <= 0.0 {
        return false;
    }
    let a = projected[i0];
    let b = projected[i1];
    let c = projected[i2];
    for &index in reflex_list {
        if *work_left == 0 {
            return false;
        }
        *work_left -= 1;
        if index == i0 || index == i1 || index == i2 {
            continue;
        }
        if ring.next[ring.prev[index]] != index {
            continue;
        }
        if point_in_triangle(projected[index], a, b, c) {
            return false;
        }
    }
    true
}

fn is_ear(projected: &[[f32; 2]], ring: &[usize], i0: usize, i1: usize, i2: usize) -> bool {
    let a = projected[i0];
    let b = projected[i1];
    let c = projected[i2];
    let cross_z = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if cross_z <= 0.0 {
        return false;
    }
    for &index in ring {
        if index == i0 || index == i1 || index == i2 {
            continue;
        }
        if point_in_triangle(projected[index], a, b, c) {
            return false;
        }
    }
    true
}

fn point_in_triangle(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let d1 = sign2(p, a, b);
    let d2 = sign2(p, b, c);
    let d3 = sign2(p, c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

fn sign2(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    (p[0] - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (p[1] - b[1])
}
