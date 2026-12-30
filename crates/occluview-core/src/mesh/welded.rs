//! A mesh from facets whose corners are welded by exact position while the file is read. Every
//! corner gets the position and the normal [`Mesh::new`] gives the unwelded triangle soup, bit
//! for bit, so the two forms draw the same, at about a quarter of the memory.

use std::sync::{Arc, OnceLock};

use glam::Vec3;
use occluview_geometry::coincident_position_key as position_key;
use occluview_geometry::{average_duplicate_normal_group, facet_normal};
use rayon::prelude::*;

use super::{
    Mesh, MeshKind, SampleUnit, Vertex, VertexSummary, next_mesh_geometry_id,
    next_mesh_topology_id, principal_axis,
};
use crate::error::CoreError;

/// Sorted positions handled by one task, and tasks per pass: together they bound the scratch
/// memory of the averaging.
const TASK_POSITIONS: usize = 1 << 15;
const TASKS_PER_PASS: usize = 32;

/// Triangles with shared positions and one file normal each.
#[derive(Debug, Default)]
pub struct WeldedFacets {
    /// Distinct positions, millimeters.
    pub positions: Vec<[f32; 3]>,
    /// Three indices into `positions` per triangle, in file order.
    pub corners: Vec<u32>,
    /// The normal written in the file, one per triangle.
    pub normals: Vec<[f32; 3]>,
}

/// Output of one task: its vertices, and `(corner, vertex within the task)` pairs.
#[derive(Default)]
struct Joined {
    vertices: Vec<(u32, [f32; 3])>,
    corners: Vec<(u32, u32)>,
}

impl Mesh {
    /// Build a triangle mesh from welded facets. Vertices are shared where position and joined
    /// normal agree; triangle and corner order stay those of the file.
    ///
    /// # Errors
    /// A corner count that is not three per normal, or an index past the positions.
    pub fn from_welded_facets(
        name: Option<String>,
        facets: WeldedFacets,
    ) -> Result<Self, CoreError> {
        let WeldedFacets {
            positions,
            mut corners,
            mut normals,
        } = facets;
        if corners.len() % 3 != 0 || corners.len() / 3 != normals.len() {
            return Err(CoreError::IndexCountNotMultipleOfThree {
                index_count: corners.len(),
            });
        }
        let position_count = u32::try_from(positions.len()).unwrap_or(u32::MAX);
        if let Some((at_index, &value)) = corners
            .iter()
            .enumerate()
            .find(|&(_, &value)| value >= position_count)
        {
            return Err(CoreError::IndexOutOfRange {
                at_index,
                value,
                vertex_count: position_count,
            });
        }
        repair_facet_normals(&positions, &corners, &mut normals);
        let mut vertices = join_shared_positions(&positions, &mut corners, &normals);
        drop((positions, normals));
        number_by_first_corner(&mut vertices, &mut corners);

        let summary = VertexSummary::of(&vertices);
        // Over the corners, not the vertices: the same sum as over the unwelded soup.
        let cached_principal_frame = principal_axis::principal_frame_of(&corners, |&index| {
            Vec3::from_array(vertices[index as usize].position)
        });
        Ok(Self {
            name,
            vertices,
            indices: corners,
            has_vertex_colors: summary.has_vertex_colors,
            has_uvs: summary.has_uvs,
            uvs_declared: false,
            kind: MeshKind::TriangleMesh,
            mm_per_unit: 1.0,
            texture: None,
            cached_bbox: summary.bbox,
            cached_principal_frame: Arc::new(OnceLock::from(cached_principal_frame)),
            topology_id: next_mesh_topology_id(),
            geometry_id: next_mesh_geometry_id(),
            sample_unit: SampleUnit::Corner,
            bvh: Arc::new(OnceLock::new()),
        })
    }
}

/// Number vertices by their first corner, the order an unwelded soup meets them in. Every
/// vertex came from a corner, so the numbering is a permutation.
fn number_by_first_corner(vertices: &mut [Vertex], corners: &mut [u32]) {
    let mut number_of = vec![u32::MAX; vertices.len()];
    let mut next = 0_u32;
    for corner in corners.iter_mut() {
        let number = &mut number_of[*corner as usize];
        if *number == u32::MAX {
            *number = next;
            next += 1;
        }
        *corner = *number;
    }
    for at in 0..vertices.len() {
        while number_of[at] as usize != at {
            let to = number_of[at] as usize;
            vertices.swap(at, to);
            number_of.swap(at, to);
        }
    }
}

fn usable(normal: [f32; 3]) -> bool {
    let n = Vec3::from_array(normal);
    n.is_finite() && n.length_squared() > f32::EPSILON
}

/// The repair [`Mesh::new`] runs on a soup, one normal per facet instead of three per corner.
fn repair_facet_normals(positions: &[[f32; 3]], corners: &[u32], normals: &mut [[f32; 3]]) {
    let geometric = |triangle: &[u32]| {
        let at = |index: u32| Vec3::from_array(positions[index as usize]);
        // The sum a soup vertex accumulates from its only facet.
        let sum = facet_normal(at(triangle[0]), at(triangle[1]), at(triangle[2]))
            .map_or(Vec3::ZERO, |normal| Vec3::ZERO + normal);
        super::normals::unit_of_sum(sum)
    };
    let usable_count = normals.par_iter().filter(|&&n| usable(n)).count();
    if usable_count == 0 || usable_count < normals.len() {
        normals
            .par_iter_mut()
            .zip(corners.par_chunks(3))
            .for_each(|(normal, triangle)| {
                if !usable(*normal) {
                    *normal = geometric(triangle).unwrap_or(Vec3::Z).to_array();
                }
            });
    } else if corners.len() > 100 {
        let (disagree, total) = normals
            .par_iter()
            .zip(corners.par_chunks(3))
            .map(|(normal, triangle)| {
                let written = Vec3::from_array(*normal).normalize_or_zero();
                match geometric(triangle) {
                    Some(unit) if written.length_squared() > f32::EPSILON => {
                        (usize::from(written.dot(unit) < 0.85), 1)
                    }
                    _ => (0, 0),
                }
            })
            .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        if total > 0 && disagree * 4 > total {
            normals
                .par_iter_mut()
                .zip(corners.par_chunks(3))
                .for_each(|(normal, triangle)| {
                    if let Some(unit) = geometric(triangle) {
                        *normal = unit.to_array();
                    }
                });
        }
    }
    normals.par_iter_mut().for_each(|normal| {
        let value = Vec3::from_array(*normal);
        if value.is_finite() && value.length_squared() > f32::EPSILON {
            let unit = value.normalize();
            if unit.is_finite() && unit != Vec3::ZERO {
                *normal = unit.to_array();
            }
        }
    });
}

/// Average the normals of corners whose positions share a key, give equal results at one
/// position one vertex, and point `corners` at those vertices.
fn join_shared_positions(
    positions: &[[f32; 3]],
    corners: &mut [u32],
    normals: &[[f32; 3]],
) -> Vec<Vertex> {
    // Corners of each position, in file order.
    let mut start = vec![0_u32; positions.len() + 1];
    for &position in corners.iter() {
        start[position as usize + 1] += 1;
    }
    for index in 1..start.len() {
        start[index] += start[index - 1];
    }
    let mut next = start.clone();
    let mut members = vec![0_u32; corners.len()];
    for (corner, &position) in (0_u32..).zip(corners.iter()) {
        members[next[position as usize] as usize] = corner;
        next[position as usize] += 1;
    }
    drop(next);
    let of = |position: u32| {
        &members[start[position as usize] as usize..start[position as usize + 1] as usize]
    };

    let mut keyed: Vec<([i32; 3], u32)> = positions
        .par_iter()
        .zip(0_u32..u32::try_from(positions.len()).unwrap_or(u32::MAX))
        .map(|(&position, index)| (position_key(position), index))
        .collect();
    keyed.par_sort_unstable();

    let mut tasks: Vec<&[([i32; 3], u32)]> = Vec::new();
    let mut rest = keyed.as_slice();
    while !rest.is_empty() {
        let mut end = TASK_POSITIONS.min(rest.len());
        while end < rest.len() && rest[end].0 == rest[end - 1].0 {
            end += 1;
        }
        let (task, later) = rest.split_at(end);
        tasks.push(task);
        rest = later;
    }

    let mut vertices = Vec::with_capacity(positions.len() + positions.len() / 8);
    // A corner list, not the index buffer, names each corner's position, so the finished
    // passes may overwrite `corners` while later ones still read `members`.
    for pass in tasks.chunks(TASKS_PER_PASS) {
        let joined: Vec<Joined> = pass
            .par_iter()
            .map(|task| join_task(task, &of, normals))
            .collect();
        for task in joined {
            let base = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
            vertices.extend(task.vertices.iter().map(|&(position, normal)| {
                Vertex::at(Vec3::from_array(positions[position as usize]))
                    .with_normal(Vec3::from_array(normal))
            }));
            for (corner, local) in task.corners {
                corners[corner as usize] = base + local;
            }
        }
    }
    vertices
}

fn join_task<'a>(
    task: &[([i32; 3], u32)],
    of: &(impl Fn(u32) -> &'a [u32] + Sync),
    normals: &[[f32; 3]],
) -> Joined {
    let mut joined = Joined::default();
    let mut group: Vec<(u32, u32)> = Vec::new();
    let mut averaged: Vec<Vec3> = Vec::new();
    for run in task.chunk_by(|a, b| a.0 == b.0) {
        group.clear();
        for &(_, position) in run {
            group.extend(of(position).iter().map(|&corner| (corner, position)));
        }
        if run.len() > 1 {
            group.sort_unstable();
        }
        averaged.clear();
        averaged.resize(group.len(), Vec3::ZERO);
        if group.len() > 1 {
            average_duplicate_normal_group(
                group.len(),
                |slot| super::normals::averaging_source(normals[group[slot].0 as usize / 3]),
                &mut averaged,
            );
        }
        let first_of_group = joined.vertices.len();
        for (&(corner, position), average) in group.iter().zip(&averaged) {
            let normal = if average.length_squared() > f32::EPSILON {
                average.to_array()
            } else {
                normals[corner as usize / 3]
            };
            let bits = normal.map(f32::to_bits);
            let found = joined.vertices[first_of_group..]
                .iter()
                .position(|&(p, n)| p == position && n.map(f32::to_bits) == bits);
            let local = found.map_or_else(
                || {
                    joined.vertices.push((position, normal));
                    joined.vertices.len() - 1
                },
                |offset| first_of_group + offset,
            );
            joined
                .corners
                .push((corner, u32::try_from(local).unwrap_or(u32::MAX)));
        }
    }
    joined
}

#[cfg(test)]
mod tests;
