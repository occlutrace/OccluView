//! Cap refinement: interior vertices for a rim-only cap at the rim's edge density.
//! Interior edges are bisected and Lawson-repaired; rim vertices and edges never move.

use std::collections::BTreeSet;

use glam::{Vec2, Vec3};

use super::cap_lawson::CapMesh;
use super::cap_support::TakenTriangles;
use super::{EditVertex, GeneratedVertexPolicy};
use crate::numeric::{basis_from_normal, count_as_f32};

/// Split an edge once it is longer than this multiple of its target length.
const BISECT_LENGTH_FACTOR: f32 = std::f32::consts::SQRT_2;

/// Refinement passes per cap; each pass bisects over-long interior edges and repairs.
const MAX_REFINE_PASSES: usize = 16;

/// Runaway cap on generated vertices per hole, as a multiple of the rim length.
const MAX_GENERATED_PER_RIM: usize = 32;

/// Interior-vertex budget per hole; above it the target scale is raised.
const CAP_INTERIOR_BUDGET: usize = 12_000;

/// Coordinate frame used to measure and triangulate the cap.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum CapDomain {
    /// Measure edge lengths and areas in the projection onto the rim plane.
    Plane,
    /// Measure them in 3D; used when the planar base is skipped or refused.
    Space,
}

/// One refinement level: `triangles` use only vertices below `vertex_count`.
pub(super) struct CapLevel {
    pub(super) vertex_count: usize,
    pub(super) triangles: Vec<[usize; 3]>,
}

/// A rim-only cap after refinement: generated interior vertices in creation
/// order, the two parents each was split from, and one entry per level.
pub(super) struct RefinedCap {
    /// Interior vertices in creation order; index `i` is local vertex `rim_len + i`
    /// in every level's triangles.
    pub(super) generated: Vec<EditVertex>,
    /// Split endpoints for `generated[i]`, both with a smaller local index.
    pub(super) parents: Vec<[usize; 2]>,
    /// Level snapshots from the repaired base triangulation to the final one.
    pub(super) levels: Vec<CapLevel>,
}

impl RefinedCap {
    pub(super) fn triangles(&self) -> &[[usize; 3]] {
        self.levels
            .last()
            .map_or(&[], |level| level.triangles.as_slice())
    }
}

/// Refine a rim-only cap over `rim` in ring order; `initial` holds rim-local triangles
/// over the same ring. No flip produces a `taken` triangle.
pub(super) fn refine_cap(
    rim: &[EditVertex],
    initial: Vec<[usize; 3]>,
    domain: CapDomain,
    taken: &TakenTriangles,
    policy: GeneratedVertexPolicy,
) -> RefinedCap {
    let rim_len = rim.len();
    let positions: Vec<Vec3> = rim
        .iter()
        .map(|vertex| Vec3::from_array(vertex.position))
        .collect();
    let mut patch = CapPatch {
        uv: (domain == CapDomain::Plane).then(|| project_to_rim_plane(&positions)),
        positions,
        scale: Vec::new(),
        vertices: rim.to_vec(),
        parents: Vec::new(),
    };
    #[expect(
        clippy::manual_midpoint,
        reason = "preserve established last-bit cap geometry"
    )]
    let scale = (0..rim_len)
        .map(|index| {
            let prev = (index + rim_len - 1) % rim_len;
            let next = (index + 1) % rim_len;
            (patch.length(index, prev) + patch.length(index, next)) * 0.5
        })
        .collect();
    patch.scale = scale;
    patch.rescale_for_budget(rim_len, &initial);

    // Repair the fan to Delaunay before splitting; the edge map stays live.
    let mut cap_mesh = CapMesh::with_taken(initial, taken.clone());
    let all_edges: BTreeSet<(usize, usize)> = cap_mesh.edges_sorted().into_iter().collect();
    patch.repair(&mut cap_mesh, all_edges);
    let mut levels = vec![CapLevel {
        vertex_count: rim_len,
        triangles: cap_mesh.triangles().to_vec(),
    }];

    for _ in 0..MAX_REFINE_PASSES {
        if !patch.bisect_pass(&mut cap_mesh, rim_len, policy) {
            break;
        }
        levels.push(CapLevel {
            vertex_count: patch.positions.len(),
            triangles: cap_mesh.triangles().to_vec(),
        });
    }

    RefinedCap {
        generated: patch.vertices.split_off(rim_len),
        parents: patch.parents,
        levels,
    }
}

fn project_to_rim_plane(rim: &[Vec3]) -> Vec<Vec2> {
    let rim_len = rim.len();
    let mut centroid = Vec3::ZERO;
    for &point in rim {
        centroid += point;
    }
    centroid /= count_as_f32(rim_len.max(1));

    // Newell normal about the centroid, avoiding f32 cancellation far from origin.
    let mut normal = Vec3::ZERO;
    for index in 0..rim_len {
        let current = rim[index] - centroid;
        let next = rim[(index + 1) % rim_len] - centroid;
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    let normal = if normal.is_finite() && normal.length_squared() > f32::EPSILON {
        normal.normalize()
    } else {
        Vec3::Z
    };
    let (tangent_u, tangent_v) = basis_from_normal(normal);
    rim.iter()
        .map(|&point| {
            let relative = point - centroid;
            Vec2::new(relative.dot(tangent_u), relative.dot(tangent_v))
        })
        .collect()
}

struct CapPatch {
    uv: Option<Vec<Vec2>>,
    positions: Vec<Vec3>,
    /// Target edge length at each vertex, in the measuring frame.
    scale: Vec<f32>,
    vertices: Vec<EditVertex>,
    parents: Vec<[usize; 2]>,
}

impl CapPatch {
    fn length(&self, u: usize, v: usize) -> f32 {
        match &self.uv {
            Some(uv) => uv[u].distance(uv[v]),
            None => self.positions[u].distance(self.positions[v]),
        }
    }

    fn area(&self, [a, b, c]: [usize; 3]) -> f64 {
        let doubled = if let Some(uv) = &self.uv {
            (uv[b] - uv[a]).perp_dot(uv[c] - uv[a]).abs()
        } else {
            let (pa, pb, pc) = (self.positions[a], self.positions[b], self.positions[c]);
            (pb - pa).cross(pc - pa).length()
        };
        f64::from(doubled * 0.5)
    }

    fn repair(&self, cap_mesh: &mut CapMesh, suspects: BTreeSet<(usize, usize)>) {
        match &self.uv {
            Some(uv) => cap_mesh.lawson(uv, suspects),
            None => cap_mesh.lawson_in_space(&self.positions, suspects),
        }
    }

    /// Bisect each over-long interior edge once and repair the result; `false` when no edge split.
    fn bisect_pass(
        &mut self,
        cap_mesh: &mut CapMesh,
        rim_len: usize,
        policy: GeneratedVertexPolicy,
    ) -> bool {
        let generated_limit = rim_len.saturating_mul(MAX_GENERATED_PER_RIM);
        let mut split_any = false;
        let mut suspects: BTreeSet<(usize, usize)> = BTreeSet::new();
        for key in cap_mesh.edges_sorted() {
            if self.positions.len() - rim_len >= generated_limit {
                break;
            }
            // Rim edges and edges a split already removed fail the live lookup.
            let Some(owners) = cap_mesh.owner_pair(key) else {
                continue;
            };
            let (u, v) = key;
            #[expect(
                clippy::manual_midpoint,
                reason = "preserve established last-bit cap geometry"
            )]
            let target = (self.scale[u] + self.scale[v]) * 0.5;
            if self.length(u, v) <= BISECT_LENGTH_FACTOR * target {
                continue;
            }
            let midpoint_index = self.positions.len();
            let midpoint = (self.positions[u] + self.positions[v]) * 0.5;
            if let Some(uv) = self.uv.as_mut() {
                let planar = (uv[u] + uv[v]) * 0.5;
                uv.push(planar);
            }
            self.vertices
                .push(midpoint_vertex(midpoint, &self.vertices, [u, v], policy));
            self.positions.push(midpoint);
            self.scale.push(target);
            self.parents.push([u, v]);
            cap_mesh.bisect(key, owners, midpoint_index, &mut suspects);
            split_any = true;
        }
        self.repair(cap_mesh, suspects);
        split_any
    }

    /// Raise the target edge scale when the estimated interior count exceeds
    /// [`CAP_INTERIOR_BUDGET`].
    fn rescale_for_budget(&mut self, rim_len: usize, initial: &[[usize; 3]]) {
        if rim_len < 3 {
            return;
        }
        let area: f64 = initial.iter().map(|&triangle| self.area(triangle)).sum();
        let mut mean_scale = 0.0_f64;
        for &s in self.scale.iter().take(rim_len) {
            mean_scale += f64::from(s);
        }
        mean_scale /= f64::from(count_as_f32(rim_len));
        let per_triangle = 3.0_f64.sqrt() / 4.0 * mean_scale * mean_scale;
        if !(per_triangle.is_finite() && per_triangle > 0.0) {
            return;
        }
        let estimated = area / per_triangle;
        let budget = f64::from(u32::try_from(CAP_INTERIOR_BUDGET).unwrap_or(u32::MAX));
        if estimated <= budget {
            return;
        }
        let factor = (estimated / budget).sqrt();
        if !factor.is_finite() {
            return;
        }
        #[allow(clippy::cast_possible_truncation)]
        let factor = factor.min(f64::from(f32::MAX)) as f32;
        for s in &mut self.scale {
            *s *= factor;
        }
    }
}

fn midpoint_vertex(
    position: Vec3,
    attrs: &[EditVertex],
    endpoints: [usize; 2],
    policy: GeneratedVertexPolicy,
) -> EditVertex {
    match policy {
        GeneratedVertexPolicy::InterpolateBoundary => {
            let mut color = [0u16; 4];
            let mut uv = [0.0f32; 2];
            for &endpoint in &endpoints {
                let vertex = &attrs[endpoint];
                for (sum, &channel) in color.iter_mut().zip(&vertex.color) {
                    *sum += u16::from(channel);
                }
                uv[0] += vertex.uv[0];
                uv[1] += vertex.uv[1];
            }
            let mut vertex = EditVertex::at(position.to_array());
            for (channel, &sum) in vertex.color.iter_mut().zip(&color) {
                *channel = u8::try_from(sum / 2).unwrap_or(u8::MAX);
            }
            vertex.uv = [uv[0] / 2.0, uv[1] / 2.0];
            vertex
        }
    }
}

#[cfg(test)]
mod tests;
