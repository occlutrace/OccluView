//! Pseudonormals and open-border flags for indexed triangles.
//!
//! The side of the surface comes from the closest feature: face normal inside
//! a face, mean of the faces on an edge, angle-weighted mean at a vertex
//! (Bærentzen & Aanæs, IEEE TVCG 2005). An edge used by one kept triangle
//! marks the open border, and masked triangles do not count. A zero-area
//! connector still joins its neighbours and counts as an edge user, but
//! contributes no normal.

use std::collections::HashMap;

use glam::{DVec3, Vec3};

use super::index::allocated_vec;
use crate::ClosestTriangleFeature;
use super::{GeometryControl, GeometryStop};

/// Per-slot and per-vertex topology of the triangles an index kept.
#[derive(Clone, Debug, Default)]
pub(super) struct Topology {
    /// Dense welded-vertex id of each corner, per slot.
    pub(super) triangle_vertices: Vec<[u32; 3]>,
    /// Unit pseudonormal of each edge of each slot (edge `k` joins corner `k`
    /// to corner `k + 1`).
    pub(super) edge_normals: Vec<[Vec3; 3]>,
    /// Bit `k` set when edge `k` of the slot is on the open border.
    pub(super) edge_border: Vec<u8>,
    /// Unit angle-weighted pseudonormal per welded vertex.
    pub(super) vertex_normals: Vec<Vec3>,
    /// Whether a welded vertex lies on the open border.
    pub(super) vertex_border: Vec<bool>,
    pub(super) orientation_coherent: bool,
}

impl Topology {
    /// The outward normal to sign against at `feature` of `slot`, and whether
    /// that feature lies on the open border. Falls back to `face` wherever a
    /// pseudonormal is missing or collapsed (a vertex whose faces cancel).
    pub(super) fn feature_normal(
        &self,
        slot: usize,
        feature: ClosestTriangleFeature,
        face: DVec3,
    ) -> (DVec3, bool) {
        let usable = |normal: Vec3| {
            let normal = normal.as_dvec3();
            if normal.is_finite() && normal.length_squared() > 0.0 {
                normal
            } else {
                face
            }
        };
        match feature {
            ClosestTriangleFeature::Face => (face, false),
            ClosestTriangleFeature::Edge(edge) => {
                let edge = usize::from(edge) % 3;
                let normal = self
                    .edge_normals
                    .get(slot)
                    .map_or(face, |normals| usable(normals[edge]));
                let border = self
                    .edge_border
                    .get(slot)
                    .is_some_and(|bits| bits & (1 << edge) != 0);
                (normal, border)
            }
            ClosestTriangleFeature::Corner(corner) => {
                let Some(&vertex) = self
                    .triangle_vertices
                    .get(slot)
                    .map(|ids| &ids[usize::from(corner) % 3])
                else {
                    return (face, false);
                };
                let vertex = vertex as usize;
                let normal = self
                    .vertex_normals
                    .get(vertex)
                    .map_or(face, |&normal| usable(normal));
                let border = self.vertex_border.get(vertex).copied().unwrap_or(false);
                (normal, border)
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct EdgeUse {
    count: u32,
    normal_sum: DVec3,
    direction_sum: i32,
}

/// Collects kept and connector triangles in source order and remaps welded
/// vertex ids to dense ids, so per-vertex arrays are sized by distinct
/// positions even when the soup repeats every corner.
#[derive(Default)]
pub(super) struct TopologyBuilder {
    dense_ids: HashMap<usize, u32>,
    edges: HashMap<(u32, u32), EdgeUse>,
    vertex_sums: Vec<DVec3>,
    triangle_ids: Vec<[u32; 3]>,
}

impl TopologyBuilder {
    pub(super) fn with_capacity(
        vertices: usize,
        triangles: usize,
        control: &GeometryControl,
    ) -> Result<Self, GeometryStop> {
        let mut dense_ids = HashMap::new();
        dense_ids
            .try_reserve(vertices)
            .map_err(|_| control.stop(GeometryStop::ResourceLimit))?;
        let mut edges = HashMap::new();
        edges
            .try_reserve(triangles.saturating_mul(3))
            .map_err(|_| control.stop(GeometryStop::ResourceLimit))?;
        Ok(Self {
            dense_ids,
            edges,
            vertex_sums: allocated_vec(vertices, control)?,
            triangle_ids: allocated_vec(triangles, control)?,
        })
    }

    fn id(&mut self, welded: usize) -> u32 {
        let next = u32::try_from(self.vertex_sums.len()).unwrap_or(u32::MAX);
        let id = *self.dense_ids.entry(welded).or_insert(next);
        if id == next {
            self.vertex_sums.push(DVec3::ZERO);
        }
        id
    }

    fn edge_key(ids: [u32; 3], edge: usize) -> (u32, u32) {
        let (a, b) = (ids[edge], ids[(edge + 1) % 3]);
        (a.min(b), a.max(b))
    }

    /// A triangle that is not indexed (zero area) but still joins its
    /// neighbours along its edges.
    pub(super) fn add_connector(
        &mut self,
        welded: [usize; 3],
        control: &GeometryControl,
    ) -> Result<(), GeometryStop> {
        let ids = welded.map(|vertex| self.id(vertex));
        for edge in 0..3 {
            control.charge_operations(1)?;
            self.edges
                .entry(Self::edge_key(ids, edge))
                .or_default()
                .count += 1;
        }
        Ok(())
    }

    /// An indexed triangle, in slot order before any reordering.
    pub(super) fn add_kept(
        &mut self,
        welded: [usize; 3],
        corners: &[DVec3; 3],
        unit_normal: DVec3,
        control: &GeometryControl,
    ) -> Result<(), GeometryStop> {
        let ids = welded.map(|vertex| self.id(vertex));
        for edge in 0..3 {
            control.charge_operations(1)?;
            let entry = self.edges.entry(Self::edge_key(ids, edge)).or_default();
            entry.count += 1;
            entry.normal_sum += unit_normal;
            entry.direction_sum += if ids[edge] < ids[(edge + 1) % 3] {
                1
            } else {
                -1
            };
        }
        for corner in 0..3 {
            let to_next = corners[(corner + 1) % 3] - corners[corner];
            let to_previous = corners[(corner + 2) % 3] - corners[corner];
            let angle = to_next.angle_between(to_previous);
            if angle.is_finite() {
                if let Some(sum) = self.vertex_sums.get_mut(ids[corner] as usize) {
                    *sum += unit_normal * angle;
                }
            }
        }
        self.triangle_ids.push(ids);
        Ok(())
    }

    pub(super) fn finish(self, control: &GeometryControl) -> Result<Topology, GeometryStop> {
        let mut vertex_border = allocated_vec(self.vertex_sums.len(), control)?;
        let mut vertex_normals = allocated_vec(self.vertex_sums.len(), control)?;
        for sum in &self.vertex_sums {
            control.charge_operations(1)?;
            vertex_border.push(false);
            vertex_normals.push(sum.normalize_or_zero().as_vec3());
        }
        let mut edge_normals = allocated_vec(self.triangle_ids.len(), control)?;
        let mut edge_border = allocated_vec(self.triangle_ids.len(), control)?;
        let mut orientation_coherent = true;
        for &ids in &self.triangle_ids {
            let mut normals = [Vec3::ZERO; 3];
            let mut border = 0u8;
            for (edge, normal) in normals.iter_mut().enumerate() {
                control.charge_operations(1)?;
                let key = Self::edge_key(ids, edge);
                let Some(entry) = self.edges.get(&key) else {
                    continue;
                };
                orientation_coherent &=
                    entry.count <= 2 && (entry.count != 2 || entry.direction_sum == 0);
                *normal = entry.normal_sum.normalize_or_zero().as_vec3();
                if entry.count == 1 {
                    border |= 1 << edge;
                    for vertex in [key.0, key.1] {
                        if let Some(flag) = vertex_border.get_mut(vertex as usize) {
                            *flag = true;
                        }
                    }
                }
            }
            edge_normals.push(normals);
            edge_border.push(border);
        }
        Ok(Topology {
            triangle_vertices: self.triangle_ids,
            edge_normals,
            edge_border,
            vertex_normals,
            vertex_border,
            orientation_coherent,
        })
    }
}
