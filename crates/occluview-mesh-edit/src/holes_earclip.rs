//! Planar ear-clipping of one boundary loop, in local ring indices.

use glam::DVec3;

use crate::holes_walk::vertex_position;
use crate::numeric::{basis_from_normal, narrow_f64_to_f32};
use crate::{MeshEditBuffers, MeshEditError};

const MAX_SMALL_EARCLIP_EDGES: usize = 64;

const LARGE_EARCLIP_WORK_BUDGET: u64 = 50_000_000;

/// Planar ear-clip of one boundary loop; an empty result means the rim was refused.
pub(crate) fn ear_clip_cap(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
) -> Result<Vec<[usize; 3]>, MeshEditError> {
    if boundary_loop.len() > MAX_SMALL_EARCLIP_EDGES {
        return ear_clip_cap_linked_ring(mesh, boundary_loop);
    }
    let loop_len = boundary_loop.len();

    let loop_len_u16 = u16::try_from(loop_len).map_err(|_| MeshEditError::InvalidOptions {
        reason: format!(
            "boundary loop length {loop_len} exceeds the conservative hole-filling limit"
        ),
    })?;
    let mut centroid = DVec3::ZERO;
    for &vertex_index in boundary_loop {
        centroid += vertex_position(mesh, vertex_index)?.as_dvec3();
    }
    centroid /= f64::from(loop_len_u16);

    let mut normal = DVec3::ZERO;
    let mut scale = 0.0_f64;
    for index in 0..loop_len {
        let current = vertex_position(mesh, boundary_loop[index])?.as_dvec3() - centroid;
        scale = scale.max(current.abs().max_element());
        let next =
            vertex_position(mesh, boundary_loop[(index + 1) % loop_len])?.as_dvec3() - centroid;
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }

    let normal_limit = scale * scale * scale * scale * f64::EPSILON;
    if !normal.is_finite() || normal.length_squared() <= normal_limit {
        return Ok(Vec::new());
    }
    let normal = normal.normalize().as_vec3();
    let (u, v) = basis_from_normal(normal);
    let centroid = centroid.as_vec3();
    let (u, v) = (u.as_dvec3(), v.as_dvec3());

    let projected: Vec<[f32; 2]> = boundary_loop
        .iter()
        .map(|&vertex_index| {
            let relative = vertex_position(mesh, vertex_index)
                .map(|position| position.as_dvec3() - centroid.as_dvec3());
            relative.map(|relative| {
                [
                    narrow_f64_to_f32(relative.dot(u)),
                    narrow_f64_to_f32(relative.dot(v)),
                ]
            })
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

    if cap_triangles.len() != loop_len - 2 {
        return Ok(Vec::new());
    }
    Ok(cap_triangles)
}

/// Linked-ring ear-clip for rims past [`MAX_SMALL_EARCLIP_EDGES`]; rims past
/// `u16::MAX` return empty.
fn ear_clip_cap_linked_ring(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
) -> Result<Vec<[usize; 3]>, MeshEditError> {
    let loop_len = boundary_loop.len();
    let Some(projected) = linked_ring_projection(mesh, boundary_loop)? else {
        return Ok(Vec::new());
    };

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
                // Neighbours' interior angles only shrink, so reflex can turn convex.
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
                // Skip one vertex before the next clip: consecutive corners rebuild
                // an exploding fan.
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

/// Projects a linked rim onto its best-fit plane; empty when the rim has no valid plane.
fn linked_ring_projection(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
) -> Result<Option<Vec<[f32; 2]>>, MeshEditError> {
    let loop_len = boundary_loop.len();
    let Ok(loop_len_u16) = u16::try_from(loop_len) else {
        return Ok(None);
    };

    let mut centroid_sum = DVec3::ZERO;
    for &vertex_index in boundary_loop {
        centroid_sum += vertex_position(mesh, vertex_index)?.as_dvec3();
    }
    let centroid = centroid_sum / f64::from(loop_len_u16);

    let mut normal = DVec3::ZERO;
    let mut scale = 0.0_f64;
    for index in 0..loop_len {
        let current = vertex_position(mesh, boundary_loop[index])?.as_dvec3() - centroid;
        scale = scale.max(current.abs().max_element());
        let next =
            vertex_position(mesh, boundary_loop[(index + 1) % loop_len])?.as_dvec3() - centroid;
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    let normal_limit = scale * scale * scale * scale * f64::EPSILON;
    if !normal.is_finite() || normal.length_squared() <= normal_limit {
        return Ok(None);
    }
    let normal = normal.normalize().as_vec3();
    let (u, v) = basis_from_normal(normal);
    let (u, v) = (u.as_dvec3(), v.as_dvec3());

    let projected: Vec<[f32; 2]> = boundary_loop
        .iter()
        .map(|&vertex_index| {
            let relative =
                vertex_position(mesh, vertex_index).map(|position| position.as_dvec3() - centroid);
            relative.map(|relative| {
                [
                    narrow_f64_to_f32(relative.dot(u)),
                    narrow_f64_to_f32(relative.dot(v)),
                ]
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(Some(projected))
}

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

fn cross_z(projected: &[[f32; 2]], i0: usize, i1: usize, i2: usize) -> f32 {
    let a = projected[i0];
    let b = projected[i1];
    let c = projected[i2];
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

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

#[cfg(test)]
mod tests {
    use super::ear_clip_cap;
    use crate::{EditVertex, MeshEditBuffers};

    #[test]
    fn small_rim_far_from_origin_ear_clips_in_its_own_plane() {
        let positions = [
            [10_000_000.0, 10_000_000.0, 10_000_000.0],
            [10_000_002.0, 10_000_001.0, 9_999_998.0],
            [10_000_004.0, 10_000_003.0, 9_999_995.0],
            [10_000_002.0, 10_000_002.0, 9_999_997.0],
        ];
        let mesh = MeshEditBuffers {
            vertices: positions.map(EditVertex::at).to_vec(),
            ..MeshEditBuffers::default()
        };
        let triangles = ear_clip_cap(&mesh, &[0, 1, 2, 3]).expect("indices are in range");
        assert_eq!(
            triangles.len(),
            2,
            "the non-degenerate rim must ear-clip into two triangles"
        );
    }

    #[test]
    fn small_rim_ear_clips_without_an_absolute_normal_gate() {
        let scale = 1.0e-5_f32;
        let positions = [
            [0.0, 0.0, 0.0],
            [scale, 0.0, 0.0],
            [scale, scale, 0.0],
            [0.0, scale, 0.0],
        ];
        let mesh = MeshEditBuffers {
            vertices: positions.map(EditVertex::at).to_vec(),
            ..MeshEditBuffers::default()
        };
        let triangles = ear_clip_cap(&mesh, &[0, 1, 2, 3]).expect("indices are in range");
        assert_eq!(triangles.len(), 2);
    }

    #[test]
    fn large_rim_ear_clips_at_small_scale() {
        let rim_len = 65usize;
        let radius = 1.0e-5_f32;
        let vertices: Vec<EditVertex> = (0..rim_len)
            .map(|index| {
                let angle = std::f32::consts::TAU * (index as f32) / (rim_len as f32);
                EditVertex::at([radius * angle.cos(), radius * angle.sin(), 0.0])
            })
            .collect();
        let mesh = MeshEditBuffers {
            vertices,
            ..MeshEditBuffers::default()
        };
        let loop_indices: Vec<usize> = (0..rim_len).collect();
        let triangles = ear_clip_cap(&mesh, &loop_indices).expect("indices are in range");
        assert_eq!(triangles.len(), rim_len - 2);
    }
}
