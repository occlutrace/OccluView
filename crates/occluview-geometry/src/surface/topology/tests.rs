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
    let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
    builder
        .add_kept(
            [0, 1, 2],
            &[corners[0], corners[1], corners[2]],
            DVec3::Z,
            &control,
        )
        .unwrap();
    builder
        .add_kept(
            [0, 2, 3],
            &[corners[0], corners[2], corners[3]],
            DVec3::Z,
            &control,
        )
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
    let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
    builder
        .add_kept(
            [0, 1, 2],
            &[corners[0], corners[1], corners[2]],
            DVec3::Z,
            &control,
        )
        .unwrap();
    builder
        .add_kept(
            [2, 0, 3],
            &[corners[2], corners[0], corners[3]],
            DVec3::Z,
            &control,
        )
        .unwrap();
    assert!(!builder.finish(&control).unwrap().orientation_coherent);
}

#[test]
fn connector_use_clears_the_shared_border_and_breaks_coherence() {
    let control = unlimited();
    let mut builder = TopologyBuilder::with_capacity(4, 2, &control).unwrap();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
    builder
        .add_kept(
            [0, 1, 2],
            &[corners[0], corners[1], corners[2]],
            DVec3::Z,
            &control,
        )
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
    builder
        .add_kept([0, 1, 2], &corners, DVec3::Z, &control)
        .unwrap();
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
    let mut builder = TopologyBuilder::with_capacity(4, 2, &control).unwrap();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y, -DVec3::Y];
    builder
        .add_kept(
            [0, 1, 2],
            &[corners[0], corners[1], corners[2]],
            DVec3::Z,
            &control,
        )
        .unwrap();
    builder
        .add_kept(
            [0, 1, 3],
            &[corners[0], corners[1], corners[3]],
            -DVec3::Z,
            &control,
        )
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
    builder
        .add_kept([0, 1, 2], &corners, DVec3::Z, &control)
        .unwrap();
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
    let mut builder = TopologyBuilder::with_capacity(5, 1, &control).unwrap();
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
    builder
        .add_kept([0, 1, 2], &corners, DVec3::Z, &control)
        .unwrap();
    for _ in 0..3 {
        builder.add_connector([2, 3, 4], &control).unwrap();
    }
    let topology = builder.finish(&control).unwrap();
    assert!(topology.orientation_coherent);
}
