//! Manifold topology tests for bridge split clipping and repair.

use std::collections::BTreeMap;

use glam::Vec3;

use super::{
    closed_cube, closed_u_prism, closed_voxel_union, exploded_cube_with_payload_seams,
    exploded_cube_with_uniform_payload, request, translated_cube,
};

use crate::bridge_split::clip::clip_bridge_surface_open;
use crate::topology::analysis::{connected_components, edge_incidence, topology_defects};
use crate::topology::{TopologyWeldPolicy, canonical_topology};
use crate::{
    BridgeSplitRequest, BridgeSplitResult, EditVertex, MeshEditBuffers, MeshTopology, split_bridge,
    split_bridge_surface, validate_bridge_split_part,
};

mod surface_split;

fn assert_closed_manifold(mesh: &MeshEditBuffers) {
    let canonical = canonical_topology(mesh, TopologyWeldPolicy::PositionOnly)
        .expect("canonical output topology");
    let incidence = edge_incidence(canonical.indices());
    let defects = topology_defects(canonical.indices(), &incidence);
    assert_eq!(defects.boundary_edges, 0);
    assert_eq!(defects.non_manifold_edges, 0);
    assert_eq!(defects.inconsistent_winding_edges, 0);
    assert_eq!(defects.non_manifold_vertices, 0);
    assert_eq!(
        connected_components(canonical.indices(), &incidence)
            .members
            .len(),
        1
    );
}

fn assert_closed_non_degenerate_parts(result: &BridgeSplitResult) {
    assert_closed_manifold(&result.part_a);
    assert_closed_manifold(&result.part_b);
    assert!(!result.part_a.indices.is_empty());
    assert!(!result.part_b.indices.is_empty());
    for mesh in [&result.part_a, &result.part_b] {
        for face in mesh.indices.as_chunks::<3>().0 {
            assert_ne!(face[0], face[1]);
            assert_ne!(face[1], face[2]);
            assert_ne!(face[2], face[0]);
            let a = Vec3::from_array(mesh.vertices[face[0] as usize].position);
            let b = Vec3::from_array(mesh.vertices[face[1] as usize].position);
            let c = Vec3::from_array(mesh.vertices[face[2] as usize].position);
            assert!((b - a).cross(c - a).length_squared() > 0.0);
        }
    }
}

fn hollow_cube_with_payload() -> MeshEditBuffers {
    let outer = closed_cube();
    let mut vertices = outer.vertices.clone();
    let inner_offset = u32::try_from(vertices.len()).expect("small fixture");
    vertices.extend(outer.vertices.iter().map(|source| {
        let mut vertex = *source;
        vertex.position = vertex.position.map(|coordinate| coordinate * 0.5);
        vertex.color = [180, 140, 100, 255];
        vertex.uv = [0.25, 0.75];
        vertex
    }));

    let mut indices = outer.indices.clone();
    indices.extend(
        outer
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|triangle| {
                [
                    inner_offset + triangle[0],
                    inner_offset + triangle[2],
                    inner_offset + triangle[1],
                ]
            }),
    );
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn closed_torus(major_segments: usize, minor_segments: usize) -> MeshEditBuffers {
    let mut vertices = Vec::with_capacity(major_segments * minor_segments);
    let major_radius = 3.0_f32;
    let minor_radius = 1.0_f32;
    for major in 0..major_segments {
        let u = std::f32::consts::TAU * major as f32 / major_segments as f32;
        for minor in 0..minor_segments {
            let v = std::f32::consts::TAU * minor as f32 / minor_segments as f32;
            let radial = major_radius + minor_radius * v.cos();
            vertices.push(EditVertex::at([
                radial * u.cos(),
                radial * u.sin(),
                minor_radius * v.sin(),
            ]));
        }
    }
    let vertex = |major: usize, minor: usize| -> u32 {
        u32::try_from((major % major_segments) * minor_segments + (minor % minor_segments))
            .expect("small fixture")
    };
    let mut indices = Vec::with_capacity(major_segments * minor_segments * 6);
    for major in 0..major_segments {
        for minor in 0..minor_segments {
            let a = vertex(major, minor);
            let b = vertex(major + 1, minor);
            let c = vertex(major + 1, minor + 1);
            let d = vertex(major, minor + 1);
            indices.extend([a, b, c, a, c, d]);
        }
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn closed_l_prism() -> MeshEditBuffers {
    closed_voxel_union([
        (-1, 0, 0),
        (-1, 1, 0),
        (-1, 0, 1),
        (0, 0, 0),
        (0, 1, 0),
        (0, 0, 1),
    ])
}

fn assert_tangent_face_keeps_its_own_rim_vertex(
    part: &MeshEditBuffers,
    tangent_color: [u8; 4],
    positions: &[[f32; 3]],
) {
    let tangent_face = part
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .find(|face| {
            face.iter()
                .all(|&index| part.vertices[index as usize].color == tangent_color)
        })
        .expect("the tangent face remains in Part A");
    for &position in positions {
        let tangent_index = tangent_face
            .iter()
            .copied()
            .find(|&index| part.vertices[index as usize].position == position)
            .expect("the tangent face retains its own rim endpoint");
        let shell_index = part
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|face| {
                !face
                    .iter()
                    .all(|&index| part.vertices[index as usize].color == tangent_color)
            })
            .flat_map(|face| face.iter().copied())
            .find(|&index| part.vertices[index as usize].position == position)
            .expect("the shell retains its own rim endpoint");
        assert_ne!(tangent_index, shell_index);
    }
}

#[test]
fn cube_produces_two_closed_manifold_parts_with_requested_gap() {
    let result = split_bridge(&closed_cube(), request()).expect("cube splits and caps");
    assert_closed_non_degenerate_parts(&result);
    let positive_min = result
        .part_a
        .vertices
        .iter()
        .map(|vertex| vertex.position[0])
        .fold(f32::INFINITY, f32::min);
    let negative_max = result
        .part_b
        .vertices
        .iter()
        .map(|vertex| vertex.position[0])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!((positive_min - negative_max - 0.05).abs() <= 2.0e-6);
    assert_eq!(result.report.part_a_cut_loops, 1);
    assert_eq!(result.report.part_b_cut_loops, 1);
}

#[test]
fn opposite_caps_face_outward() {
    let result = split_bridge(&closed_cube(), request()).expect("cube splits and caps");
    let cap_normal_x = |mesh: &MeshEditBuffers, boundary_x: f32| -> Vec<f32> {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|face| {
                let points = [
                    Vec3::from_array(mesh.vertices[face[0] as usize].position),
                    Vec3::from_array(mesh.vertices[face[1] as usize].position),
                    Vec3::from_array(mesh.vertices[face[2] as usize].position),
                ];
                points
                    .iter()
                    .all(|point| (point.x - boundary_x).abs() <= 1.0e-6)
                    .then(|| (points[1] - points[0]).cross(points[2] - points[0]).x)
            })
            .collect()
    };
    let positive_cap = cap_normal_x(&result.part_a, 0.025);
    let negative_cap = cap_normal_x(&result.part_b, -0.025);
    assert!(!positive_cap.is_empty() && positive_cap.iter().all(|normal| *normal < 0.0));
    assert!(!negative_cap.is_empty() && negative_cap.iter().all(|normal| *normal > 0.0));
}

#[test]
fn uniform_stl_soup_matches_indexed_manifold_behavior() {
    let result = split_bridge(&exploded_cube_with_uniform_payload(), request())
        .expect("soup splits and caps");
    assert_closed_non_degenerate_parts(&result);
    assert_eq!(result.report.part_a_cut_loops, 1);
    assert_eq!(result.report.part_b_cut_loops, 1);
}

#[test]
fn payload_seam_soup_succeeds_end_to_end() {
    let result = split_bridge(&exploded_cube_with_payload_seams(), request())
        .expect("payload-seamed soup splits and caps");
    assert_closed_non_degenerate_parts(&result);
}

#[test]
fn surface_split_caps_nested_connector_surfaces_as_a_planar_ring() {
    let result = split_bridge_surface(&hollow_cube_with_payload(), request())
        .expect("nested surface shells split");

    for part in [&result.part_a, &result.part_b] {
        assert_closed_manifold(part);
        assert!(
            part.vertices
                .iter()
                .all(|vertex| vertex.position[0].abs() >= 0.024_999)
        );
    }
    assert!(
        result
            .part_a
            .vertices
            .iter()
            .all(|vertex| vertex.position[0] >= 0.024_999)
    );
    assert!(
        result
            .part_b
            .vertices
            .iter()
            .all(|vertex| vertex.position[0] <= -0.024_999)
    );
    assert_eq!(result.report.part_a_cut_loops, 2);
    assert_eq!(result.report.part_b_cut_loops, 2);
}
