//! Edge and vertex pseudonormals, open-border flags and winding coherence for an
//! indexed triangle set. Zero-area connectors add edge uses and may add dense vertex
//! ids, but no face normal or winding direction.

use std::collections::HashMap;

use glam::{DVec3, Vec3};

use crate::ClosestTriangleFeature;

use super::control::allocated_vec;
use super::{GeometryControl, GeometryStop};

/// Triangle data, welded-vertex normals and border flags, including connector-only vertices.
#[derive(Clone, Debug, Default)]
pub(super) struct Topology {
    /// Dense vertex id of each corner per kept triangle slot; ids are assigned in first-use order.
    pub(super) triangle_vertices: Vec<[u32; 3]>,
    /// Unit pseudonormal of edge `k` per slot; zero when the contributions cancel.
    pub(super) edge_normals: Vec<[Vec3; 3]>,
    /// Bit `k` set when edge `k` of the slot is used by exactly one triangle, kept or
    /// connector.
    pub(super) edge_border: Vec<u8>,
    /// Angle-weighted unit pseudonormal of kept faces per welded vertex; zero if none or canceled.
    pub(super) vertex_normals: Vec<Vec3>,
    /// Whether the welded vertex is an endpoint of an edge whose border bit is set.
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

#[derive(Clone, Copy, Default)]
struct EdgeUse {
    /// Uses by kept and connector triangles.
    count: u32,
    /// Sum of the unit face normals of the kept uses.
    normal_sum: DVec3,
    /// Kept uses from the lower to the higher dense id minus the reverse uses.
    direction_sum: i32,
}

#[derive(Default)]
pub(super) struct TopologyBuilder {
    dense_ids: HashMap<usize, u32>,
    edges: HashMap<(u32, u32), EdgeUse>,
    vertex_sums: Vec<DVec3>,
    triangle_ids: Vec<[u32; 3]>,
}

impl TopologyBuilder {
    /// Reserve for `vertices` welded vertices and `triangles` triangles; a refusal returns a stop.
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

    fn id(&mut self, vertex: usize) -> u32 {
        let next = u32::try_from(self.vertex_sums.len()).unwrap_or(u32::MAX);
        let id = *self.dense_ids.entry(vertex).or_insert(next);
        if id == next {
            self.vertex_sums.push(DVec3::ZERO);
        }
        id
    }

    fn edge_key(ids: [u32; 3], edge: usize) -> (u32, u32) {
        let (a, b) = (ids[edge], ids[(edge + 1) % 3]);
        (a.min(b), a.max(b))
    }

    /// Record a zero-area triangle: its corners may add dense vertex ids and its edges
    /// add a use, but it adds no normal or direction.
    pub(super) fn add_connector(
        &mut self,
        vertices: [usize; 3],
        control: &GeometryControl,
    ) -> Result<(), GeometryStop> {
        let ids = vertices.map(|vertex| self.id(vertex));
        for edge in 0..3 {
            control.charge_operations(1)?;
            self.edges
                .entry(Self::edge_key(ids, edge))
                .or_default()
                .count += 1;
        }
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

    /// Consume the builder into a [`Topology`]; fails on a control stop or refused allocation.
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

#[cfg(test)]
mod tests {
    use glam::{DVec3, Vec3};

    use crate::ClosestTriangleFeature;
    use crate::surface::GeometryControl;

    use super::TopologyBuilder;

    fn unlimited() -> GeometryControl {
        GeometryControl::unlimited()
    }

    #[test]
    fn one_triangle_reports_three_open_edges_and_the_face_normal() {
        let control = unlimited();
        let mut builder = TopologyBuilder::with_capacity(3, 1, &control).unwrap();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
        builder
            .add_kept([0, 1, 2], &corners, DVec3::Z, &control)
            .unwrap();
        let topology = builder.finish(&control).unwrap();
        assert_eq!(topology.edge_border, vec![0b111]);
        assert_eq!(topology.vertex_border, vec![true, true, true]);
        assert!(topology.orientation_coherent);
        for normal in topology.edge_normals[0] {
            assert!((normal - Vec3::Z).length() < 1e-6);
        }
        for normal in &topology.vertex_normals {
            assert!((*normal - Vec3::Z).length() < 1e-6);
        }
    }

    #[test]
    fn opposite_winding_across_a_shared_edge_is_coherent() {
        let control = unlimited();
        let mut builder = TopologyBuilder::with_capacity(4, 2, &control).unwrap();
        let corners = [
            DVec3::ZERO,
            DVec3::X,
            DVec3::X + DVec3::Y,
            DVec3::Y,
        ];
        builder
            .add_kept([0, 1, 2], &[corners[0], corners[1], corners[2]], DVec3::Z, &control)
            .unwrap();
        builder
            .add_kept([0, 2, 3], &[corners[0], corners[2], corners[3]], DVec3::Z, &control)
            .unwrap();
        let topology = builder.finish(&control).unwrap();
        assert!(topology.orientation_coherent);
        assert_eq!(topology.edge_border, vec![0b011, 0b110]);
        for normal in [topology.edge_normals[0][2], topology.edge_normals[1][0]] {
            assert!((normal - Vec3::Z).length() < 1e-6);
        }
    }

    #[test]
    fn same_winding_across_a_shared_edge_is_incoherent() {
        let control = unlimited();
        let mut builder = TopologyBuilder::with_capacity(4, 2, &control).unwrap();
        let corners = [
            DVec3::ZERO,
            DVec3::X,
            DVec3::X + DVec3::Y,
            DVec3::Y,
        ];
        builder
            .add_kept([0, 1, 2], &[corners[0], corners[1], corners[2]], DVec3::Z, &control)
            .unwrap();
        builder
            .add_kept([2, 0, 3], &[corners[2], corners[0], corners[3]], DVec3::Z, &control)
            .unwrap();
        assert!(!builder.finish(&control).unwrap().orientation_coherent);
    }

    #[test]
    fn connector_use_clears_the_shared_border_and_breaks_coherence() {
        let control = unlimited();
        let mut builder = TopologyBuilder::with_capacity(4, 2, &control).unwrap();
        let corners = [
            DVec3::ZERO,
            DVec3::X,
            DVec3::X + DVec3::Y,
            DVec3::Y,
        ];
        builder
            .add_kept([0, 1, 2], &[corners[0], corners[1], corners[2]], DVec3::Z, &control)
            .unwrap();
        builder.add_connector([0, 1, 3], &control).unwrap();
        let topology = builder.finish(&control).unwrap();
        assert_eq!(topology.edge_border, vec![0b110]);
        assert_eq!(topology.vertex_border, vec![true, true, true, false]);
        assert_eq!(topology.triangle_vertices.len(), 1);
        assert_eq!(topology.vertex_normals[3], Vec3::ZERO);
        assert!(!topology.orientation_coherent);
        assert!((topology.edge_normals[0][0] - Vec3::Z).length() < 1e-6);
    }

    #[test]
    fn feature_normal_marks_edge_and_corner_of_an_isolated_triangle_as_border() {
        let control = unlimited();
        let mut builder = TopologyBuilder::with_capacity(3, 1, &control).unwrap();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
        builder.add_kept([0, 1, 2], &corners, DVec3::Z, &control).unwrap();
        let topology = builder.finish(&control).unwrap();
        let face = DVec3::Z;

        let (normal, border) = topology.feature_normal(0, ClosestTriangleFeature::Face, face);
        assert_eq!(normal, face);
        assert!(!border);

        for feature in [ClosestTriangleFeature::Edge(1), ClosestTriangleFeature::Corner(0)] {
            let (normal, border) = topology.feature_normal(0, feature, face);
            assert!((normal - DVec3::Z).length() < 1e-6);
            assert!(border, "{feature:?} of an isolated triangle is on the border");
        }
    }

    #[test]
    fn feature_normal_falls_back_to_the_face_when_a_pseudonormal_cancels() {
        let control = unlimited();
        let mut builder = TopologyBuilder::with_capacity(4, 2, &control).unwrap();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::Y, -DVec3::Y];
        builder
            .add_kept([0, 1, 2], &[corners[0], corners[1], corners[2]], DVec3::Z, &control)
            .unwrap();
        builder
            .add_kept([0, 1, 3], &[corners[0], corners[1], corners[3]], -DVec3::Z, &control)
            .unwrap();
        let topology = builder.finish(&control).unwrap();
        let face = DVec3::X;

        let (normal, border) = topology.feature_normal(0, ClosestTriangleFeature::Edge(0), face);
        assert_eq!(normal, face);
        assert!(!border);
        let (normal, border) = topology.feature_normal(0, ClosestTriangleFeature::Corner(0), face);
        assert_eq!(normal, face);
        assert!(border);
    }

    #[test]
    fn vertex_and_edge_normals_weight_kept_faces_by_angle() {
        let control = unlimited();
        let mut builder = TopologyBuilder::with_capacity(4, 2, &control).unwrap();
        builder
            .add_kept(
                [0, 1, 2],
                &[DVec3::ZERO, DVec3::X, DVec3::Y],
                DVec3::Z,
                &control,
            )
            .unwrap();
        builder
            .add_kept(
                [0, 1, 3],
                &[DVec3::ZERO, DVec3::Y, DVec3::Y + DVec3::Z],
                DVec3::X,
                &control,
            )
            .unwrap();
        let topology = builder.finish(&control).unwrap();
        let first = (DVec3::X + 2.0 * DVec3::Z).normalize();
        let second = (2.0 * DVec3::X + DVec3::Z).normalize();
        assert!((topology.vertex_normals[0].as_dvec3() - first).length() < 1e-6);
        assert!((topology.vertex_normals[1].as_dvec3() - second).length() < 1e-6);
        let edge = (DVec3::X + DVec3::Z).normalize();
        assert!((topology.edge_normals[0][0].as_dvec3() - edge).length() < 1e-6);
    }

    #[test]
    fn feature_normal_wraps_edge_and_corner_ids_modulo_three() {
        let control = unlimited();
        let mut builder = TopologyBuilder::with_capacity(3, 1, &control).unwrap();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
        builder.add_kept([0, 1, 2], &corners, DVec3::Z, &control).unwrap();
        let topology = builder.finish(&control).unwrap();
        let face = DVec3::Z;
        for (wrapped, plain) in [
            (ClosestTriangleFeature::Edge(3), ClosestTriangleFeature::Edge(0)),
            (ClosestTriangleFeature::Corner(4), ClosestTriangleFeature::Corner(1)),
        ] {
            assert_eq!(
                topology.feature_normal(0, wrapped, face),
                topology.feature_normal(0, plain, face)
            );
        }
    }

    #[test]
    fn connector_only_edges_do_not_affect_orientation_coherence() {
        let control = unlimited();
        let mut builder = TopologyBuilder::with_capacity(5, 1, &control).unwrap();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
        builder.add_kept([0, 1, 2], &corners, DVec3::Z, &control).unwrap();
        for _ in 0..3 {
            builder.add_connector([2, 3, 4], &control).unwrap();
        }
        let topology = builder.finish(&control).unwrap();
        assert!(topology.orientation_coherent);
    }
}
