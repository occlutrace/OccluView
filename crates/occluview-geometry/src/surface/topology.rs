//! Edge and vertex pseudonormals, open-border flags and winding coherence for an
//! indexed triangle set.


use glam::{DVec3, Vec3};

use crate::ClosestTriangleFeature;

use super::control::allocated_vec;
use super::{GeometryControl, GeometryStop};

/// Triangle data, welded-vertex normals and border flags, including connector-only vertices.
#[derive(Clone, Debug, Default)]
pub(super) struct Topology {
    pub(super) triangle_vertices: Vec<[u32; 3]>,
    pub(super) edge_normals: Vec<[Vec3; 3]>,
    /// Bit `k` set when edge `k` of the slot is used by exactly one triangle, kept or connector.
    pub(super) edge_border: Vec<u8>,
    pub(super) vertex_normals: Vec<Vec3>,
    pub(super) vertex_border: Vec<bool>,
    /// Whether kept-triangle edges have at most two uses and zero net direction when used twice.
    pub(super) orientation_coherent: bool,
}

impl Topology {
    /// Unit pseudonormal at `feature` of `slot` and open-border flag; unusable normals use `face`.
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

/// One triangle's use of an edge, filed under the edge's lower vertex id.
#[derive(Clone, Copy, Default)]
struct EdgeUse {
    other: u32,
    /// Kept triangle that owns the edge, or [`CONNECTOR`].
    triangle: u32,
    slot: u8,
    forward: bool,
}

/// Marks a welded vertex that has no dense id yet.
const NO_ID: u32 = u32::MAX;

/// Marks an edge use by a zero-area triangle: it counts, but has no normal or direction.
const CONNECTOR: u32 = u32::MAX;

#[derive(Default)]
pub(super) struct TopologyBuilder {
    /// Dense id per welded vertex index, [`NO_ID`] where unused. A table, not a map: this is
    /// read three times a triangle.
    dense_ids: Vec<u32>,
    vertex_sums: Vec<DVec3>,
    triangle_ids: Vec<[u32; 3]>,
    unit_normals: Vec<DVec3>,
    connector_ids: Vec<[u32; 3]>,
}

impl TopologyBuilder {
    pub(super) fn with_capacity(
        vertices: usize,
        triangles: usize,
        control: &GeometryControl,
    ) -> Result<Self, GeometryStop> {
        Ok(Self {
            dense_ids: allocated_vec(vertices, control)?,
            vertex_sums: allocated_vec(vertices, control)?,
            triangle_ids: allocated_vec(triangles, control)?,
            unit_normals: allocated_vec(triangles, control)?,
            connector_ids: Vec::new(),
        })
    }

    fn id(&mut self, vertex: usize) -> u32 {
        let next = u32::try_from(self.vertex_sums.len()).unwrap_or(u32::MAX);
        if vertex >= self.dense_ids.len() {
            self.dense_ids.resize(vertex + 1, NO_ID);
        }
        let slot = &mut self.dense_ids[vertex];
        if *slot == NO_ID {
            *slot = next;
            self.vertex_sums.push(DVec3::ZERO);
        }
        *slot
    }

    fn edge_key(ids: [u32; 3], edge: usize) -> (u32, u32) {
        let (a, b) = (ids[edge], ids[(edge + 1) % 3]);
        (a.min(b), a.max(b))
    }

    /// Record a zero-area triangle: its corners may add dense vertex ids and its edges
    /// add a use, but no normal or direction.
    pub(super) fn add_connector(
        &mut self,
        vertices: [usize; 3],
        control: &GeometryControl,
    ) -> Result<(), GeometryStop> {
        let ids = vertices.map(|vertex| self.id(vertex));
        control.charge_operations(3)?;
        self.connector_ids
            .try_reserve(1)
            .map_err(|_| control.stop(GeometryStop::ResourceLimit))?;
        self.connector_ids.push(ids);
        Ok(())
    }

    /// Append a non-degenerate triangle; `corners` are transformed points matching `vertices`.
    pub(super) fn add_kept(
        &mut self,
        vertices: [usize; 3],
        corners: &[DVec3; 3],
        unit_normal: DVec3,
        control: &GeometryControl,
    ) -> Result<(), GeometryStop> {
        let ids = vertices.map(|vertex| self.id(vertex));
        control.charge_operations(3)?;
        for corner in 0..3 {
            let to_next = corners[(corner + 1) % 3] - corners[corner];
            let to_previous = corners[(corner + 2) % 3] - corners[corner];
            let angle = to_next.angle_between(to_previous);
            if angle.is_finite()
                && let Some(sum) = self.vertex_sums.get_mut(ids[corner] as usize)
            {
                *sum += unit_normal * angle;
            }
        }
        self.triangle_ids.push(ids);
        self.unit_normals.push(unit_normal);
        Ok(())
    }

    /// Every edge use grouped by the edge's lower vertex, each group in the order the
    /// triangles were added: group `v` is `uses[starts[v]..starts[v + 1]]`.
    fn edge_uses(
        &self,
        control: &GeometryControl,
    ) -> Result<(Vec<usize>, Vec<EdgeUse>), GeometryStop> {
        let vertices = self.vertex_sums.len();
        let mut starts = allocated_vec(vertices + 1, control)?;
        starts.resize(vertices + 1, 0usize);
        for &ids in self.triangle_ids.iter().chain(&self.connector_ids) {
            for edge in 0..3 {
                starts[Self::edge_key(ids, edge).0 as usize + 1] += 1;
            }
        }
        for vertex in 0..vertices {
            starts[vertex + 1] += starts[vertex];
        }
        let total = starts[vertices];
        let mut uses = allocated_vec(total, control)?;
        uses.resize(total, EdgeUse::default());
        let mut next = allocated_vec(vertices, control)?;
        next.extend_from_slice(&starts[..vertices]);
        let kept = self
            .triangle_ids
            .iter()
            .enumerate()
            .map(|(index, &ids)| (u32::try_from(index).unwrap_or(CONNECTOR), ids));
        let connectors = self.connector_ids.iter().map(|&ids| (CONNECTOR, ids));
        for (triangle, ids) in kept.chain(connectors) {
            for (slot, edge) in (0u8..).zip(0..3) {
                let (low, high) = Self::edge_key(ids, edge);
                uses[next[low as usize]] = EdgeUse {
                    other: high,
                    triangle,
                    slot,
                    forward: ids[edge] < ids[(edge + 1) % 3],
                };
                next[low as usize] += 1;
            }
        }
        Ok((starts, uses))
    }

    /// Consume the builder into a [`Topology`]; fails on a control stop or refused allocation.
    pub(super) fn finish(self, control: &GeometryControl) -> Result<Topology, GeometryStop> {
        let mut vertex_border = allocated_vec(self.vertex_sums.len(), control)?;
        let mut vertex_normals = allocated_vec(self.vertex_sums.len(), control)?;
        for sum in &self.vertex_sums {
            control.charge_operations(1)?;
            vertex_border.push(false);
            vertex_normals.push(sum.normalize_or_zero().as_vec3());
        }

        let (starts, mut uses) = self.edge_uses(control)?;
        let mut edge_normals = allocated_vec(self.triangle_ids.len(), control)?;
        edge_normals.resize(self.triangle_ids.len(), [Vec3::ZERO; 3]);
        let mut edge_border = allocated_vec(self.triangle_ids.len(), control)?;
        edge_border.resize(self.triangle_ids.len(), 0u8);
        let mut orientation_coherent = true;
        for (low, range) in starts.windows(2).enumerate() {
            let group = &mut uses[range[0]..range[1]];
            // Stable, so normals are still summed in triangle order.
            group.sort_by_key(|used| used.other);
            for edge in group.chunk_by(|a, b| a.other == b.other) {
                control.charge_operations(1)?;
                let mut normal_sum = DVec3::ZERO;
                let mut direction_sum = 0i32;
                let mut kept = false;
                for used in edge.iter().filter(|used| used.triangle != CONNECTOR) {
                    kept = true;
                    normal_sum += self.unit_normals[used.triangle as usize];
                    direction_sum += if used.forward { 1 } else { -1 };
                }
                if !kept {
                    continue;
                }
                orientation_coherent &= edge.len() <= 2 && (edge.len() != 2 || direction_sum == 0);
                let normal = normal_sum.normalize_or_zero().as_vec3();
                let open = edge.len() == 1;
                for used in edge.iter().filter(|used| used.triangle != CONNECTOR) {
                    let triangle = used.triangle as usize;
                    edge_normals[triangle][usize::from(used.slot)] = normal;
                    if open {
                        edge_border[triangle] |= 1 << used.slot;
                    }
                }
                if open {
                    for vertex in [low, edge[0].other as usize] {
                        if let Some(flag) = vertex_border.get_mut(vertex) {
                            *flag = true;
                        }
                    }
                }
            }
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

#[cfg(test)]
mod tests;
