use glam::{DVec3, Vec3};

use crate::ClosestTriangleFeature;
use crate::surface::{GeometryControl, GeometryStop, KeyGroups};

use super::{CROWDED, Facets, NOT_KEPT, Topology};

mod reference;

use reference::serial_topology;

fn unlimited() -> GeometryControl {
    GeometryControl::unlimited()
}

/// Triangles in source order; the corners name vertices by any number.
#[derive(Default)]
struct TopologyBuilder {
    corners: Vec<u32>,
    slot_of: Vec<u32>,
    sources: Vec<u32>,
    points: Vec<[DVec3; 3]>,
    normals: Vec<DVec3>,
}

impl TopologyBuilder {
    fn add(&mut self, vertices: [u32; 3], slot: u32) {
        self.corners.extend(vertices);
        self.slot_of.push(slot);
    }

    fn add_connector(&mut self, vertices: [u32; 3]) {
        self.add(vertices, NOT_KEPT);
    }

    fn add_kept(&mut self, vertices: [u32; 3], points: &[DVec3; 3], normal: DVec3) {
        self.sources
            .push(u32::try_from(self.slot_of.len()).unwrap());
        self.add(vertices, u32::try_from(self.points.len()).unwrap());
        self.points.push(*points);
        self.normals.push(normal);
    }

    fn with_facets<T>(&self, read: impl FnOnce(&Facets<'_>) -> T) -> T {
        let groups = KeyGroups::build(
            self.corners.len(),
            |corner| Some([self.corners[corner], 0, 0]),
            || false,
        )
        .unwrap();
        read(&Facets {
            vertex_of: groups.group_of(),
            corners_at: &groups.members().unwrap(),
            vertices: groups.first().len(),
            slot_of: &self.slot_of,
            sources: &self.sources,
            points: &self.points,
            normals: &self.normals,
        })
    }

    fn finish(&self, control: &GeometryControl) -> Result<Topology, GeometryStop> {
        self.with_facets(|facets| facets.topology(control))
    }
}

#[test]
fn one_triangle_reports_three_open_edges_and_the_face_normal() {
    let control = unlimited();
    let mut builder = TopologyBuilder::default();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
    builder.add_kept([0, 1, 2], &corners, DVec3::Z);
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
    let mut builder = TopologyBuilder::default();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
    builder.add_kept([0, 1, 2], &[corners[0], corners[1], corners[2]], DVec3::Z);
    builder.add_kept([0, 2, 3], &[corners[0], corners[2], corners[3]], DVec3::Z);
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
    let mut builder = TopologyBuilder::default();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
    builder.add_kept([0, 1, 2], &[corners[0], corners[1], corners[2]], DVec3::Z);
    builder.add_kept([2, 0, 3], &[corners[2], corners[0], corners[3]], DVec3::Z);
    assert!(!builder.finish(&control).unwrap().orientation_coherent);
}

#[test]
fn connector_use_clears_the_shared_border_and_breaks_coherence() {
    let control = unlimited();
    let mut builder = TopologyBuilder::default();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
    builder.add_kept([0, 1, 2], &[corners[0], corners[1], corners[2]], DVec3::Z);
    builder.add_connector([0, 1, 3]);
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
    let mut builder = TopologyBuilder::default();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
    builder.add_kept([0, 1, 2], &corners, DVec3::Z);
    let topology = builder.finish(&control).unwrap();
    let face = DVec3::Z;

    let (normal, border) = topology.feature_normal(0, ClosestTriangleFeature::Face, face);
    assert_eq!(normal, face);
    assert!(!border);

    for feature in [
        ClosestTriangleFeature::Edge(1),
        ClosestTriangleFeature::Corner(0),
    ] {
        let (normal, border) = topology.feature_normal(0, feature, face);
        assert!((normal - DVec3::Z).length() < 1e-6);
        assert!(
            border,
            "{feature:?} of an isolated triangle is on the border"
        );
    }
}

#[test]
fn feature_normal_falls_back_to_the_face_when_a_pseudonormal_cancels() {
    let control = unlimited();
    let mut builder = TopologyBuilder::default();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y, -DVec3::Y];
    builder.add_kept([0, 1, 2], &[corners[0], corners[1], corners[2]], DVec3::Z);
    builder.add_kept([0, 1, 3], &[corners[0], corners[1], corners[3]], -DVec3::Z);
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
    let mut builder = TopologyBuilder::default();
    builder.add_kept([0, 1, 2], &[DVec3::ZERO, DVec3::X, DVec3::Y], DVec3::Z);
    builder.add_kept(
        [0, 1, 3],
        &[DVec3::ZERO, DVec3::Y, DVec3::Y + DVec3::Z],
        DVec3::X,
    );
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
    let mut builder = TopologyBuilder::default();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
    builder.add_kept([0, 1, 2], &corners, DVec3::Z);
    let topology = builder.finish(&control).unwrap();
    let face = DVec3::Z;
    for (wrapped, plain) in [
        (
            ClosestTriangleFeature::Edge(3),
            ClosestTriangleFeature::Edge(0),
        ),
        (
            ClosestTriangleFeature::Corner(4),
            ClosestTriangleFeature::Corner(1),
        ),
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
    let mut builder = TopologyBuilder::default();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
    builder.add_kept([0, 1, 2], &corners, DVec3::Z);
    for _ in 0..3 {
        builder.add_connector([2, 3, 4]);
    }
    let topology = builder.finish(&control).unwrap();
    assert!(topology.orientation_coherent);
}

/// Triangles over few vertices: shared, repeated and folded edges, connectors with a repeated
/// corner, and a vertex every triangle can meet.
fn tangled(triangles: u32, vertices: u32) -> TopologyBuilder {
    let mut builder = TopologyBuilder::default();
    let mut state = 0x2545_F491_4F6C_DD1Du64 ^ u64::from(vertices);
    let mut draw = |limit: u32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        u32::try_from((state >> 20) % u64::from(limit)).unwrap()
    };
    let point = |vertex: u32| {
        let at = f64::from(vertex);
        DVec3::new((at * 1.7).sin(), (at * 2.3).cos(), (at * 0.9).sin()) * 3.1
    };
    for _ in 0..triangles {
        let hub = if draw(3) == 0 { 0 } else { draw(vertices) };
        let ids = [hub, draw(vertices), draw(vertices)];
        let points = ids.map(point);
        let normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize_or_zero();
        if draw(6) == 0 || normal == DVec3::ZERO {
            builder.add_connector(ids);
        } else {
            builder.add_kept(ids, &points, normal);
        }
    }
    builder
}

#[test]
fn every_core_gives_the_bits_of_one_pass_in_triangle_order() {
    let control = unlimited();
    for (triangles, vertices) in [(40, 60), (900, 700), (3_000, 90), (6_000, 5_000)] {
        let builder = tangled(triangles, vertices);
        let expected = builder.with_facets(serial_topology);
        let found = builder.finish(&control).unwrap();
        let bits = |normal: Vec3| normal.to_array().map(f32::to_bits);
        assert_eq!(found.triangle_vertices, expected.triangle_vertices);
        assert_eq!(found.edge_border, expected.edge_border);
        assert_eq!(found.vertex_border, expected.vertex_border);
        assert_eq!(found.orientation_coherent, expected.orientation_coherent);
        for (found, expected) in [
            (
                found.edge_normals.as_flattened(),
                expected.edge_normals.as_flattened(),
            ),
            (&found.vertex_normals, &expected.vertex_normals),
        ] {
            assert!(
                found
                    .iter()
                    .copied()
                    .map(bits)
                    .eq(expected.iter().copied().map(bits)),
                "{triangles} triangles over {vertices} vertices"
            );
        }
    }
}

#[test]
fn the_tangled_mesh_has_crowded_and_ordinary_vertices() {
    tangled(3_000, 90).with_facets(|facets| {
        assert!(facets.corners_at.of(0).len() > CROWDED);
    });
    tangled(6_000, 5_000).with_facets(|facets| {
        assert!((0..facets.vertices).any(|vertex| facets.corners_at.of(vertex).len() <= CROWDED));
        assert!((0..facets.vertices).any(|vertex| facets.corners_at.of(vertex).len() > CROWDED));
    });
}

#[test]
fn twenty_thousand_triangles_on_one_edge_are_summed_once() {
    let control = unlimited();
    let mut builder = TopologyBuilder::default();
    let points = [DVec3::ZERO, DVec3::X, DVec3::Y];
    for _ in 0..20_000 {
        builder.add_kept([0, 1, 2], &points, DVec3::Z);
    }
    let topology = builder.finish(&control).unwrap();
    assert!(!topology.orientation_coherent);
    assert_eq!(topology.edge_normals[19_999], [Vec3::Z; 3]);
    assert!(topology.edge_border.iter().all(|&bits| bits == 0));
}
