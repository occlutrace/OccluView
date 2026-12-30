//! Edge and vertex pseudonormals, open-border flags and winding coherence for an
//! indexed triangle set.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DVec3, Vec3};
use rayon::prelude::*;

use crate::ClosestTriangleFeature;

use super::key_groups::Members;
use super::parallel::collected;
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

/// Marks a source triangle that is not kept.
pub(super) const NOT_KEPT: u32 = u32::MAX;

/// Corners at a vertex above which its edges are sorted once instead of searched by every
/// triangle: a fan around one vertex would otherwise cost the square of its size.
const CROWDED: usize = 64;

/// The kept triangles, the zero-area connectors between them, and who meets at every vertex.
/// A corner is `3 * source + k`; ids number the welded vertices by first appearance.
pub(super) struct Facets<'a> {
    /// Welded vertex of every source corner; unused where the triangle is skipped.
    pub(super) vertex_of: &'a [u32],
    /// Corners of kept triangles and connectors at every welded vertex, ascending.
    pub(super) corners_at: &'a Members,
    pub(super) vertices: usize,
    /// Kept slot of every source triangle, [`NOT_KEPT`] for the others.
    pub(super) slot_of: &'a [u32],
    /// Source triangle of every kept slot, ascending.
    pub(super) sources: &'a [u32],
    pub(super) points: &'a [[DVec3; 3]],
    pub(super) normals: &'a [DVec3],
}

/// What the triangles around one edge say about it.
#[derive(Clone, Copy)]
struct EdgeFact {
    normal: Vec3,
    open: bool,
    coherent: bool,
}

/// One triangle's use of an edge: its kept slot or [`NOT_KEPT`], and whether it runs from the
/// lower vertex to the higher.
type EdgeUse = (u32, bool);

impl EdgeFact {
    /// `uses` must name the kept triangles in ascending order: their normals are summed in it.
    fn of(uses: impl Iterator<Item = EdgeUse>, normals: &[DVec3]) -> Self {
        let mut count = 0usize;
        let mut direction = 0i64;
        let mut sum = DVec3::ZERO;
        for (slot, forward) in uses {
            count += 1;
            // A connector counts, but has no normal or direction.
            if slot != NOT_KEPT {
                sum += normals[slot as usize];
                direction += if forward { 1 } else { -1 };
            }
        }
        Self {
            normal: sum.normalize_or_zero().as_vec3(),
            open: count == 1,
            coherent: count <= 2 && (count != 2 || direction == 0),
        }
    }
}

/// Edges of the crowded vertices, by the higher vertex.
type CrowdedEdges = BTreeMap<u32, Vec<(u32, EdgeFact)>>;

impl Facets<'_> {
    fn corners_of(&self, source: u32) -> [u32; 3] {
        let first = source as usize * 3;
        [
            self.vertex_of[first],
            self.vertex_of[first + 1],
            self.vertex_of[first + 2],
        ]
    }

    /// Uses of the edges from `vertex`, with the other vertex and the corner that names it here.
    /// Every use of an edge between two different vertices comes up once.
    fn uses_at(&self, vertex: u32) -> impl Iterator<Item = (u32, u32, EdgeUse)> + '_ {
        self.corners_at
            .of(vertex as usize)
            .iter()
            .flat_map(move |&corner| {
                let (source, at) = (corner / 3, corner as usize % 3);
                let ids = self.corners_of(source);
                let slot = self.slot_of[source as usize];
                let (next, previous) = (ids[(at + 1) % 3], ids[(at + 2) % 3]);
                [
                    (next, corner, (slot, vertex < next)),
                    (previous, corner, (slot, previous < vertex)),
                ]
            })
    }

    /// Sum of the facet normals at `vertex`, weighted by corner angle, in triangle order.
    fn vertex_normal(&self, vertex: u32) -> Vec3 {
        let mut sum = DVec3::ZERO;
        for &corner in self.corners_at.of(vertex as usize) {
            let slot = self.slot_of[corner as usize / 3];
            if slot == NOT_KEPT {
                continue;
            }
            let points = &self.points[slot as usize];
            let at = corner as usize % 3;
            let to_next = points[(at + 1) % 3] - points[at];
            let to_previous = points[(at + 2) % 3] - points[at];
            let angle = to_next.angle_between(to_previous);
            if angle.is_finite() {
                sum += self.normals[slot as usize] * angle;
            }
        }
        sum.normalize_or_zero().as_vec3()
    }

    fn crowded_edges(&self, control: &GeometryControl) -> Result<CrowdedEdges, GeometryStop> {
        let crowded: Vec<u32> = (0..self.vertices)
            .into_par_iter()
            .filter(|&vertex| self.corners_at.of(vertex).len() > CROWDED)
            .filter_map(|vertex| u32::try_from(vertex).ok())
            .collect();
        crowded
            .into_par_iter()
            .map(|vertex| {
                if let Some(stop) = control.checkpoint() {
                    return Err(stop);
                }
                let mut uses: Vec<_> = self.uses_at(vertex).collect();
                // Corners ascend with the triangles, so the normals are summed in their order.
                uses.sort_unstable();
                let edges = uses
                    .chunk_by(|a, b| a.0 == b.0)
                    .map(|edge| {
                        let uses = edge.iter().map(|&(_, _, used)| used);
                        (edge[0].0, EdgeFact::of(uses, self.normals))
                    })
                    .collect();
                Ok((vertex, edges))
            })
            .collect()
    }

    fn edge_fact(&self, ends: [u32; 2], crowded: &CrowdedEdges) -> EdgeFact {
        let (low, high) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
        if self.corners_at.of(low as usize).len() > CROWDED
            && let Some(edges) = crowded.get(&low)
            && let Ok(found) = edges.binary_search_by_key(&high, |&(other, _)| other)
        {
            return edges[found].1;
        }
        let uses = self
            .uses_at(low)
            .filter(|&(other, ..)| other == high)
            .map(|(_, _, used)| used);
        EdgeFact::of(uses, self.normals)
    }

    /// Pseudonormals, borders and coherence. Every sum runs in triangle order inside one task,
    /// so the result does not depend on the threads.
    pub(super) fn topology(&self, control: &GeometryControl) -> Result<Topology, GeometryStop> {
        control.charge_operations(self.vertices as u64)?;
        let vertex_normals = collected(
            (0..self.vertices)
                .into_par_iter()
                .map(|vertex| self.vertex_normal(u32::try_from(vertex).unwrap_or(u32::MAX))),
            control,
        )?;
        let triangle_vertices = collected(
            self.sources
                .par_iter()
                .map(|&source| self.corners_of(source)),
            control,
        )?;
        if let Some(stop) = control.checkpoint() {
            return Err(stop);
        }

        let crowded = self.crowded_edges(control)?;
        control.charge_operations(self.sources.len() as u64 * 3)?;
        let coherent = AtomicBool::new(true);
        let mut edge_normals = Vec::new();
        let mut edge_border = Vec::new();
        let refused = |_| control.stop(GeometryStop::ResourceLimit);
        edge_normals
            .try_reserve_exact(self.sources.len())
            .map_err(refused)?;
        edge_border
            .try_reserve_exact(self.sources.len())
            .map_err(refused)?;
        triangle_vertices
            .par_iter()
            .map(|&[a, b, c]| {
                let edges = [[a, b], [b, c], [c, a]].map(|ends| self.edge_fact(ends, &crowded));
                if edges.iter().any(|edge| !edge.coherent) {
                    coherent.store(false, Ordering::Relaxed);
                }
                let open = edges.map(|edge| u8::from(edge.open));
                (
                    edges.map(|edge| edge.normal),
                    open[0] | (open[1] << 1) | (open[2] << 2),
                )
            })
            .unzip_into_vecs(&mut edge_normals, &mut edge_border);
        if let Some(stop) = control.checkpoint() {
            return Err(stop);
        }

        // An open edge has one use, so the triangle that marks its ends is at both of them.
        let vertex_border = collected(
            (0..self.vertices).into_par_iter().map(|vertex| {
                self.corners_at.of(vertex).iter().any(|&corner| {
                    let slot = self.slot_of[corner as usize / 3];
                    let at = corner % 3;
                    slot != NOT_KEPT
                        && edge_border[slot as usize] & ((1 << at) | (1 << ((at + 2) % 3))) != 0
                })
            }),
            control,
        )?;
        Ok(Topology {
            triangle_vertices,
            edge_normals,
            edge_border,
            vertex_normals,
            vertex_border,
            orientation_coherent: coherent.into_inner(),
        })
    }
}

#[cfg(test)]
mod tests;
