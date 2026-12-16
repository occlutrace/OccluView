//! Interior-vertex cap refinement; the rim stays fixed.

use std::collections::BTreeSet;

use glam::{DVec3, Vec2, Vec3};

use super::cap_lawson::CapMesh;
use super::cap_support::TakenTriangles;
use super::{EditVertex, GeneratedVertexPolicy};
use crate::numeric::{basis_from_normal, count_as_f32, narrow_f64_to_f32};

const BISECT_LENGTH_FACTOR: f32 = std::f32::consts::SQRT_2;

const MAX_REFINE_PASSES: usize = 16;

const MAX_GENERATED_PER_RIM: usize = 32;

const CAP_INTERIOR_BUDGET: usize = 12_000;

/// `Plane` uses the rim plane; `Space` uses 3D.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum CapDomain {
    Plane,
    Space,
}

pub(super) struct CapLevel {
    pub(super) vertex_count: usize,
    pub(super) triangles: Vec<[usize; 3]>,
}

pub(super) struct RefinedCap {
    /// Interior vertices; `i` is local vertex `rim_len + i`.
    pub(super) generated: Vec<EditVertex>,
    /// Split endpoints for `generated[i]`, both lower local indices.
    pub(super) parents: Vec<[usize; 2]>,
    /// Cap triangle snapshots from repair to final.
    pub(super) levels: Vec<CapLevel>,
}

impl RefinedCap {
    pub(super) fn triangles(&self) -> &[[usize; 3]] {
        self.levels
            .last()
            .map_or(&[], |level| level.triangles.as_slice())
    }
}

/// Refines a rim-only cap from a ring-ordered `rim` of at least three vertices.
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
    let projected = (domain == CapDomain::Plane).then(|| project_to_rim_plane(&positions));
    let uv = projected.filter(|uv| uv.len() == rim_len && uv.iter().all(|point| point.is_finite()));
    let mut patch = CapPatch {
        uv,
        positions,
        scale: Vec::new(),
        vertices: rim.to_vec(),
        parents: Vec::new(),
    };
    let scale = (0..rim_len)
        .map(|index| {
            let prev = (index + rim_len - 1) % rim_len;
            let next = (index + 1) % rim_len;
            average_f32(patch.length(index, prev), patch.length(index, next))
        })
        .collect();
    patch.scale = scale;
    patch.rescale_for_budget(rim_len, &initial);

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
    let mut centroid = DVec3::ZERO;
    for &point in rim {
        centroid += point.as_dvec3();
    }
    centroid /= f64::from(count_as_f32(rim_len.max(1)));

    // Newell normal about the centroid avoids far-origin cancellation.
    let mut normal = DVec3::ZERO;
    for index in 0..rim_len {
        let current = rim[index].as_dvec3() - centroid;
        let next = rim[(index + 1) % rim_len].as_dvec3() - centroid;
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    let normal = if normal.is_finite() && normal.length_squared() > f64::EPSILON {
        normal.normalize().as_vec3()
    } else {
        Vec3::Z
    };
    let (tangent_u, tangent_v) = basis_from_normal(normal);
    let (tangent_u, tangent_v) = (tangent_u.as_dvec3(), tangent_v.as_dvec3());
    let mut projected = Vec::with_capacity(rim_len);
    for &point in rim {
        let relative = point.as_dvec3() - centroid;
        let x = relative.dot(tangent_u);
        let y = relative.dot(tangent_v);
        let (x, y) = (narrow_f64_to_f32(x), narrow_f64_to_f32(y));
        if !x.is_finite() || !y.is_finite() {
            return Vec::new();
        }
        projected.push(Vec2::new(x, y));
    }
    projected
}

#[expect(
    clippy::manual_midpoint,
    reason = "preserve established last-bit cap geometry while avoiding overflow"
)]
fn average_f32(a: f32, b: f32) -> f32 {
    let midpoint = (a + b) * 0.5;
    if midpoint.is_finite() || !a.is_finite() || !b.is_finite() {
        midpoint
    } else {
        a * 0.5 + b * 0.5
    }
}

fn average_vec2(a: Vec2, b: Vec2) -> Vec2 {
    Vec2::new(average_f32(a.x, b.x), average_f32(a.y, b.y))
}

fn average_vec3(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        average_f32(a.x, b.x),
        average_f32(a.y, b.y),
        average_f32(a.z, b.z),
    )
}

struct CapPatch {
    uv: Option<Vec<Vec2>>,
    positions: Vec<Vec3>,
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
            // Rim edges and removed split edges fail the live lookup.
            let Some(owners) = cap_mesh.owner_pair(key) else {
                continue;
            };
            let (u, v) = key;
            let target = average_f32(self.scale[u], self.scale[v]);
            let length = self.length(u, v);
            if !(length.is_finite() && target.is_finite() && target > 0.0) {
                continue;
            }
            if length <= BISECT_LENGTH_FACTOR * target {
                continue;
            }
            let midpoint = average_vec3(self.positions[u], self.positions[v]);
            let planar = self.uv.as_ref().map(|uv| average_vec2(uv[u], uv[v]));
            if !midpoint.is_finite() || planar.is_some_and(|point| !point.is_finite()) {
                continue;
            }
            let midpoint_index = self.positions.len();
            if let (Some(uv), Some(planar)) = (self.uv.as_mut(), planar) {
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
        #[expect(
            clippy::cast_possible_truncation,
            reason = "factor is finite and capped at f32::MAX"
        )]
        let factor = factor.min(f64::from(f32::MAX)) as f32;
        for s in &mut self.scale {
            let scaled = *s * factor;
            *s = if scaled.is_finite() { scaled } else { f32::MAX };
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
            for &endpoint in &endpoints {
                let vertex = &attrs[endpoint];
                for (sum, &channel) in color.iter_mut().zip(&vertex.color) {
                    *sum += u16::from(channel);
                }
            }
            let first = attrs[endpoints[0]].uv;
            let second = attrs[endpoints[1]].uv;
            let mut vertex = EditVertex::at(position.to_array());
            for (channel, &sum) in vertex.color.iter_mut().zip(&color) {
                *channel = u8::try_from(sum / 2).unwrap_or(u8::MAX);
            }
            vertex.uv = [
                average_f32(first[0], second[0]),
                average_f32(first[1], second[1]),
            ];
            vertex
        }
    }
}

#[cfg(test)]
mod tests;
