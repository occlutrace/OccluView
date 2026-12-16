//! Manifold topology tests for bridge split clipping and repair.

use std::collections::BTreeMap;

use glam::Vec3;

use super::{
    closed_cube, closed_u_prism, closed_voxel_union, exploded_cube_with_payload_seams,
    exploded_cube_with_uniform_payload, request, translated_cube,
};

use crate::bridge_split::clip::clip_bridge_surface_open;
use crate::topology::{TopologyWeldPolicy, canonical_topology};
use crate::topology_analysis::{connected_components, edge_incidence, topology_defects};
use crate::{
    BridgeSplitRequest, BridgeSplitResult, EditVertex, MeshEditBuffers, MeshTopology, split_bridge,
    split_bridge_surface, validate_bridge_split_part,
};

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

#[test]
fn surface_split_keeps_lumen_open_for_coplanar_branch_and_caps_far_region() {
    const TANGENT_COLOR: [u8; 4] = [23, 101, 219, 255];
    let request = BridgeSplitRequest {
        center: Vec3::ZERO,
        normal: Vec3::Z,
        kerf_mm: 0.05,
        disc_radius_mm: 60.0,
        max_disc_radius_mm: 60.0,
    };
    let mut source = hollow_cube_with_payload();
    let far_region = translated_cube(Vec3::new(4.0, 0.0, 0.0));
    let far_offset = u32::try_from(source.vertices.len()).expect("small fixture");
    source.vertices.extend(far_region.vertices);
    source.indices.extend(
        far_region
            .indices
            .into_iter()
            .map(|index| index + far_offset),
    );

    // Take an inner-rim segment from the clipper so the fixture follows the
    // emitted cut-line subdivision.
    let baseline = clip_bridge_surface_open(&source, request)
        .expect("baseline surface clip exposes the inner rim");
    let inner_segment = baseline
        .part_a_cut_edges
        .iter()
        .find_map(|&[first, second]| {
            let first = baseline.part_a.vertices[first as usize].position;
            let second = baseline.part_a.vertices[second as usize].position;
            let on_inner_rim = |point: [f32; 3]| {
                (point[1] + 0.5).abs() <= 1.0e-6
                    && (point[2] - 0.025).abs() <= 1.0e-6
                    && point[0].abs() <= 0.5 + 1.0e-6
            };
            (on_inner_rim(first) && on_inner_rim(second) && (first[0] - second[0]).abs() > 1.0e-6)
                .then_some([first, second])
        })
        .expect("the clipper emits a horizontal inner-rim segment at +kerf/2");
    let plane_z = inner_segment[0][2].midpoint(inner_segment[1][2]);
    assert!((plane_z - 0.025).abs() <= 1.0e-6);
    let tangent_start = u32::try_from(source.vertices.len()).expect("small fixture");
    for position in [
        inner_segment[0],
        inner_segment[1],
        [
            inner_segment[0][0].midpoint(inner_segment[1][0]),
            0.0,
            plane_z,
        ],
    ] {
        let mut vertex = EditVertex::at(position);
        vertex.color = TANGENT_COLOR;
        source.vertices.push(vertex);
    }
    source
        .indices
        .extend([tangent_start, tangent_start + 1, tangent_start + 2]);

    let result = split_bridge_surface(&source, request)
        .expect("branched inner cut preserves the useful surface split");
    assert_eq!(result.report.part_a_cut_loops, 1);
    assert_eq!(result.report.part_b_cut_loops, 3);

    assert_tangent_face_keeps_its_own_rim_vertex(
        &result.part_a,
        TANGENT_COLOR,
        &[inner_segment[0], inner_segment[1]],
    );

    let planar_non_tangent_faces: Vec<_> = result
        .part_a
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|face| {
            face.iter().all(|&index| {
                (result.part_a.vertices[index as usize].position[2] - plane_z).abs() <= 1.0e-6
            }) && !face
                .iter()
                .all(|&index| result.part_a.vertices[index as usize].color == TANGENT_COLOR)
        })
        .collect();
    assert!(!planar_non_tangent_faces.is_empty());
    assert!(planar_non_tangent_faces.iter().all(|face| {
        face.iter()
            .all(|index| result.part_a.vertices[*index as usize].position[0] >= 3.0)
    }));
}

#[test]
fn surface_split_keeps_a_one_point_payload_touch_separate_from_the_cap() {
    const TANGENT_COLOR: [u8; 4] = [17, 93, 211, 255];
    let mut source = closed_cube();
    let tangent = u32::try_from(source.vertices.len()).expect("small fixture");
    for position in [[0.025, -1.0, -1.0], [1.0, -0.8, -1.0], [1.0, -1.0, -0.8]] {
        let mut vertex = EditVertex::at(position);
        vertex.color = TANGENT_COLOR;
        source.vertices.push(vertex);
    }
    source.indices.extend([tangent, tangent + 1, tangent + 2]);

    let result = split_bridge_surface(&source, request()).expect("surface split succeeds");
    assert_eq!(result.report.part_a_cut_loops, 1);
    let tangent_face = result
        .part_a
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .find(|face| {
            face.iter()
                .all(|&index| result.part_a.vertices[index as usize].color == TANGENT_COLOR)
        })
        .expect("the one-point triangle remains in Part A");
    let tangent_corner = tangent_face
        .iter()
        .copied()
        .find(|&index| result.part_a.vertices[index as usize].position == [0.025, -1.0, -1.0])
        .expect("tangent corner lies on the cap rim");
    let shell_corner = result
        .part_a
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|face| {
            !face
                .iter()
                .all(|&index| result.part_a.vertices[index as usize].color == TANGENT_COLOR)
        })
        .flat_map(|face| face.iter().copied())
        .find(|&index| result.part_a.vertices[index as usize].position == [0.025, -1.0, -1.0])
        .expect("the shell still uses its own rim vertex");

    assert_ne!(tangent_corner, shell_corner);
}

#[test]
fn surface_split_leaves_a_rim_coincident_tangent_edge_uncapped() {
    const TANGENT_COLOR: [u8; 4] = [19, 97, 213, 255];
    let mut source = closed_cube();
    let tangent = u32::try_from(source.vertices.len()).expect("small fixture");
    for position in [[0.025, -1.0, -1.0], [0.025, -1.0, 0.025], [1.0, -0.8, -0.4]] {
        let mut vertex = EditVertex::at(position);
        vertex.color = TANGENT_COLOR;
        source.vertices.push(vertex);
    }
    source.indices.extend([tangent, tangent + 1, tangent + 2]);

    let result = split_bridge_surface(&source, request()).expect("surface split succeeds");
    assert_eq!(result.report.part_a_cut_loops, 0);
    assert_tangent_face_keeps_its_own_rim_vertex(
        &result.part_a,
        TANGENT_COLOR,
        &[[0.025, -1.0, -1.0], [0.025, -1.0, 0.025]],
    );
}

#[test]
fn exact_original_stl_vertex_fan_closes_through_source_corner_aliases() {
    let mut source = exploded_cube_with_uniform_payload();
    for vertex in &mut source.vertices {
        if vertex.position == [1.0, 1.0, 1.0] {
            vertex.position[0] = 0.025;
        }
    }
    assert!(source.indices.as_chunks::<3>().0.iter().any(|face| {
        face.iter()
            .filter(|&&index| source.vertices[index as usize].position[0] == 0.025)
            .count()
            == 1
            && face
                .iter()
                .all(|&index| source.vertices[index as usize].position[0] >= 0.025)
    }));

    let result = split_bridge(&source, request()).expect("source-corner soup closes");

    assert_closed_non_degenerate_parts(&result);
    assert_eq!(result.report.part_a_cut_loops, 1);
}

#[test]
fn near_plane_source_vertex_caps_without_a_split_rim() {
    let mut mesh = closed_cube();
    mesh.vertices[1].position[0] = 0.025_001;
    let result = split_bridge(&mesh, request()).expect("snapped vertex remains a closed rim");
    assert_closed_non_degenerate_parts(&result);
}

#[test]
fn every_simple_cut_loop_is_capped_atomically() {
    let result = split_bridge(&closed_torus(32, 16), request()).expect("torus splits and caps");
    assert_closed_non_degenerate_parts(&result);
    assert_eq!(result.report.part_a_cut_loops, 2);
    assert_eq!(result.report.part_b_cut_loops, 2);
}

#[test]
fn concave_planar_connector_loop_caps_completely() {
    let result = split_bridge(&closed_l_prism(), request()).expect("concave prism splits and caps");
    assert_closed_non_degenerate_parts(&result);
    assert_eq!(result.report.part_a_cut_loops, 1);
    assert_eq!(result.report.part_b_cut_loops, 1);
}

#[test]
fn open_surface_split_preserves_natural_source_borders() {
    let mut source = closed_cube();
    source.indices.drain(0..3);

    let result = split_bridge_surface(&source, request()).expect("open surface clips");

    assert!(!result.part_a.indices.is_empty());
    assert!(!result.part_b.indices.is_empty());
    assert!(!result.report.parts_closed);
    assert_eq!(
        result.report.part_a_triangles,
        result.part_a.triangle_count()
    );
    assert_eq!(
        result.report.part_b_triangles,
        result.part_b.triangle_count()
    );
}

#[test]
fn complete_split_is_deterministic() {
    let mesh = closed_torus(20, 10);
    let first = split_bridge(&mesh, request()).expect("first split");
    let second = split_bridge(&mesh, request()).expect("second split");
    assert_eq!(first, second);
}

#[test]
fn side_with_multiple_physical_components_is_returned_as_one_logical_part() {
    let source = closed_u_prism();
    let original = source.clone();

    let result = split_bridge(&source, request()).expect("multi-shell logical side");

    assert_eq!(validate_bridge_split_part(&result.part_a), Ok(2));
    assert_eq!(validate_bridge_split_part(&result.part_b), Ok(1));
    assert_eq!(source, original);
}

#[test]
fn full_supported_kerf_range_produces_closed_parts() {
    for kerf_mm in [0.01, 1.0] {
        let mut split_request = request();
        split_request.kerf_mm = kerf_mm;
        let result = split_bridge(&closed_cube(), split_request).expect("supported kerf");
        assert_eq!(result.report.kerf_mm, kerf_mm);
        assert_eq!(result.report.part_a_cut_loops, 1);
        assert_eq!(result.report.part_b_cut_loops, 1);
        assert_eq!(validate_bridge_split_part(&result.part_a), Ok(1));
        assert_eq!(validate_bridge_split_part(&result.part_b), Ok(1));
    }
}

#[test]
fn split_welds_payload_seams_on_the_new_cut_rim() {
    let result = split_bridge(&exploded_cube_with_payload_seams(), request())
        .expect("payload-seamed closed surface splits");

    assert_eq!(cut_boundary_edge_count(&result.part_a, 0.025), 0);
    assert_eq!(cut_boundary_edge_count(&result.part_b, -0.025), 0);
    assert_eq!(validate_bridge_split_part(&result.part_a), Ok(1));
    assert_eq!(validate_bridge_split_part(&result.part_b), Ok(1));
}

fn cut_boundary_edge_count(mesh: &MeshEditBuffers, plane_x: f32) -> usize {
    let mut edges = BTreeMap::<(u32, u32), usize>::new();
    for face in mesh.indices.as_chunks::<3>().0 {
        for [first, second] in [[face[0], face[1]], [face[1], face[2]], [face[2], face[0]]] {
            let edge = if first < second {
                (first, second)
            } else {
                (second, first)
            };
            *edges.entry(edge).or_default() += 1;
        }
    }
    edges
        .into_iter()
        .filter(|((first, second), count)| {
            *count == 1
                && [*first, *second].into_iter().all(|index| {
                    (mesh.vertices[index as usize].position[0] - plane_x).abs() <= 1.0e-5
                })
        })
        .count()
}

#[test]
fn tiny_cube_splits_into_closed_parts() {
    let scale = 1.0e-18_f32;
    let mut mesh = closed_cube();
    for vertex in &mut mesh.vertices {
        vertex.position = vertex.position.map(|value| value * scale);
    }
    let mut tiny = request();
    tiny.kerf_mm = 1.0e-19;
    tiny.disc_radius_mm = 1.0;
    tiny.max_disc_radius_mm = 1.0;

    let result = split_bridge(&mesh, tiny).expect("tiny cube splits and caps");

    assert_eq!(validate_bridge_split_part(&result.part_a), Ok(1));
    assert_eq!(validate_bridge_split_part(&result.part_b), Ok(1));
    for part in [&result.part_a, &result.part_b] {
        for face in part.indices.as_chunks::<3>().0 {
            let corners = face.map(|index| {
                glam::DVec3::from_array(part.vertices[index as usize].position.map(f64::from))
            });
            assert!(
                (corners[1] - corners[0])
                    .cross(corners[2] - corners[0])
                    .length_squared()
                    > 0.0
            );
        }
    }
    assert_eq!(result.report.part_a_cut_loops, 1);
    assert_eq!(result.report.part_b_cut_loops, 1);
}
