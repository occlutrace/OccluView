//! Tests for bridge split preflight validation and error contracts.

use glam::Vec3;

use super::{closed_cube, exploded_cube_with_payload_seams, request, translated_cube};
use crate::bridge_split::validate::validate_separation;
use crate::{
    BridgeSplitError, EditVertex, MeshEditBuffers, MeshEditError, MeshTopology, split_bridge,
    validate_bridge_split, validate_bridge_split_part, validate_bridge_split_request,
};

fn concatenated(first: MeshEditBuffers, second: MeshEditBuffers) -> MeshEditBuffers {
    let offset = u32::try_from(first.vertices.len()).expect("small fixture");
    let mut vertices = first.vertices;
    vertices.extend(second.vertices);
    let mut indices = first.indices;
    indices.extend(second.indices.into_iter().map(|index| index + offset));
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn disconnected_cubes() -> MeshEditBuffers {
    concatenated(
        translated_cube(Vec3::new(-3.0, 0.0, 0.0)),
        translated_cube(Vec3::new(3.0, 0.0, 0.0)),
    )
}

fn point_touching_cubes_with_separate_topology() -> MeshEditBuffers {
    concatenated(closed_cube(), translated_cube(Vec3::splat(2.0)))
}

fn closed_tetrahedra_sharing_only_one_vertex() -> MeshEditBuffers {
    let positions = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [-1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, -1.0],
    ];
    let first = [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3];
    let second = [0, 5, 4, 0, 4, 6, 0, 6, 5, 4, 5, 6];
    MeshEditBuffers {
        vertices: positions.into_iter().map(EditVertex::at).collect(),
        indices: first.into_iter().chain(second).collect(),
        topology: MeshTopology::TriangleMesh,
    }
}

fn collinear_tetrahedron() -> MeshEditBuffers {
    MeshEditBuffers {
        vertices: [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
        ]
        .into_iter()
        .map(EditVertex::at)
        .collect(),
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        topology: MeshTopology::TriangleMesh,
    }
}

#[test]
fn point_cloud_is_rejected() {
    let mesh = MeshEditBuffers {
        vertices: vec![EditVertex::at([0.0, 0.0, 0.0])],
        indices: Vec::new(),
        topology: MeshTopology::PointCloud,
    };

    assert_eq!(
        validate_bridge_split(&mesh, request()).unwrap_err(),
        BridgeSplitError::Mesh(MeshEditError::UnsupportedPointCloud)
    );
}

#[test]
fn malformed_indices_are_rejected() {
    let mut mesh = closed_cube();
    mesh.indices.pop();

    assert!(matches!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::Mesh(MeshEditError::MalformedMesh { .. }))
    ));
}

#[test]
fn out_of_range_index_is_rejected() {
    let mut mesh = closed_cube();
    mesh.indices[0] = u32::try_from(mesh.vertices.len()).expect("small fixture");

    assert!(matches!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::Mesh(MeshEditError::MalformedMesh { .. }))
    ));
}

#[test]
fn non_finite_vertex_payload_is_rejected() {
    let mut mesh = closed_cube();
    mesh.vertices[0].position[1] = f32::NAN;

    assert!(matches!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::Mesh(MeshEditError::MalformedMesh { .. }))
    ));
}

#[test]
fn non_finite_uv_is_rejected_but_normals_are_repaired() {
    let mut bad_normal = closed_cube();
    for vertex in &mut bad_normal.vertices {
        vertex.normal = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    }
    assert!(validate_bridge_split(&bad_normal, request()).is_ok());
    let result = split_bridge(&bad_normal, request()).expect("corrupt normals are repairable");
    for part in [&result.part_a, &result.part_b] {
        assert!(
            part.vertices
                .iter()
                .all(|vertex| vertex.normal.into_iter().all(f32::is_finite))
        );
        assert!(validate_bridge_split_part(part).is_ok());
    }

    let mut bad_uv = closed_cube();
    bad_uv.vertices[3].uv[1] = f32::NAN;
    assert!(matches!(
        validate_bridge_split(&bad_uv, request()),
        Err(BridgeSplitError::Mesh(MeshEditError::MalformedMesh { .. }))
    ));
}

#[test]
fn invalid_plane_normal_is_rejected() {
    for normal in [Vec3::ZERO, Vec3::new(f32::INFINITY, 0.0, 0.0)] {
        let mut invalid = request();
        invalid.normal = normal;
        assert!(matches!(
            validate_bridge_split(&closed_cube(), invalid),
            Err(BridgeSplitError::InvalidRequest { .. })
        ));
    }
}

#[test]
fn invalid_center_is_rejected() {
    let mut invalid = request();
    invalid.center = Vec3::new(0.0, f32::NAN, 0.0);
    assert!(matches!(
        validate_bridge_split(&closed_cube(), invalid),
        Err(BridgeSplitError::InvalidRequest { .. })
    ));
}

#[test]
fn invalid_kerf_is_rejected() {
    for kerf_mm in [0.0, -0.01, f32::NAN, f32::INFINITY] {
        let mut invalid = request();
        invalid.kerf_mm = kerf_mm;
        assert!(matches!(
            validate_bridge_split(&closed_cube(), invalid),
            Err(BridgeSplitError::InvalidRequest { .. })
        ));
    }
}

#[test]
fn invalid_disc_radius_is_rejected() {
    for max_disc_radius_mm in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let mut invalid = request();
        invalid.max_disc_radius_mm = max_disc_radius_mm;
        assert!(matches!(
            validate_bridge_split(&closed_cube(), invalid),
            Err(BridgeSplitError::InvalidRequest { .. })
        ));
    }
}

#[test]
fn invalid_selected_disc_radius_is_rejected() {
    for disc_radius_mm in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let mut invalid = request();
        invalid.disc_radius_mm = disc_radius_mm;
        assert!(matches!(
            validate_bridge_split(&closed_cube(), invalid),
            Err(BridgeSplitError::InvalidRequest { .. })
        ));
    }
}

#[test]
fn empty_triangle_mesh_is_rejected() {
    let mesh = MeshEditBuffers::default();
    assert!(matches!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::EmptyInput)
    ));
}

#[test]
fn empty_output_part_is_rejected() {
    assert!(matches!(
        validate_bridge_split_part(&MeshEditBuffers::default()),
        Err(BridgeSplitError::EmptyInput)
    ));
}

#[test]
fn open_mesh_is_rejected() {
    let mut mesh = closed_cube();
    mesh.indices.truncate(mesh.indices.len() - 3);

    assert!(matches!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::OpenOrNonManifold {
            boundary_edges,
            non_manifold_edges: 0,
            ..
        }) if boundary_edges > 0
    ));
}

#[test]
fn non_manifold_edge_is_rejected() {
    let mut mesh = closed_cube();
    let tip = u32::try_from(mesh.vertices.len()).expect("small fixture");
    mesh.vertices.push(EditVertex::at([0.0, -2.0, 0.0]));
    mesh.indices.extend([0, 1, tip]);

    assert!(matches!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::OpenOrNonManifold {
            non_manifold_edges,
            ..
        }) if non_manifold_edges > 0
    ));
}

#[test]
fn face_collapsed_by_geometric_seam_recovery_is_rejected() {
    let mut mesh = closed_cube();
    mesh.vertices[1].position = mesh.vertices[0].position;

    assert!(matches!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::DegenerateInput { faces }) if faces > 0
    ));
}

#[test]
fn collinear_faces_are_rejected_before_splitting() {
    let mesh = collinear_tetrahedron();
    assert_eq!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::DegenerateInput { faces: 4 })
    );
}

#[test]
fn collinear_faces_are_rejected_in_closed_output_parts() {
    assert_eq!(
        validate_bridge_split_part(&collinear_tetrahedron()),
        Err(BridgeSplitError::DegenerateInput { faces: 4 })
    );
}

#[test]
fn inconsistent_winding_is_rejected() {
    let mut mesh = closed_cube();
    mesh.indices.swap(0, 1);

    assert!(matches!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::OpenOrNonManifold {
            inconsistent_winding_edges,
            ..
        }) if inconsistent_winding_edges > 0
    ));
}

#[test]
fn disconnected_target_is_rejected() {
    assert_eq!(
        validate_bridge_split(&disconnected_cubes(), request()).unwrap_err(),
        BridgeSplitError::DisconnectedInput { components: 2 }
    );
}

#[test]
fn disconnected_closed_output_part_is_validated_component_wise() {
    assert_eq!(validate_bridge_split_part(&disconnected_cubes()), Ok(2));
}

#[test]
fn separate_closed_output_components_are_not_welded_at_one_touching_point() {
    assert_eq!(
        validate_bridge_split_part(&point_touching_cubes_with_separate_topology()),
        Ok(2)
    );
}

#[test]
fn closed_stl_soup_passes_geometric_preflight() {
    let mesh = exploded_cube_with_payload_seams();
    validate_bridge_split(&mesh, request()).expect("closed soup is valid");
}

#[test]
fn bowtie_vertex_is_rejected_even_when_every_edge_has_two_faces() {
    assert!(matches!(
        validate_bridge_split(&closed_tetrahedra_sharing_only_one_vertex(), request()),
        Err(BridgeSplitError::OpenOrNonManifold {
            boundary_edges: 0,
            non_manifold_edges: 0,
            non_manifold_vertices: 1,
            ..
        })
    ));
}

#[test]
fn signed_zero_position_seams_are_geometrically_identical() {
    let mut mesh = exploded_cube_with_payload_seams();
    for vertex in &mut mesh.vertices {
        vertex.position[0] += 1.0;
    }
    for (index, vertex) in mesh.vertices.iter_mut().enumerate() {
        if vertex.position[0] == 0.0 && index % 2 == 0 {
            vertex.position[0] = -0.0;
        }
    }

    validate_bridge_split(&mesh, request()).expect("signed zero is the same position");
}

#[test]
fn near_coincident_payload_seam_is_not_tolerance_welded() {
    let mut mesh = exploded_cube_with_payload_seams();
    mesh.vertices[0].position[0] += 1.0e-6;

    assert!(matches!(
        validate_bridge_split(&mesh, request()),
        Err(BridgeSplitError::OpenOrNonManifold { boundary_edges, .. }) if boundary_edges > 0
    ));
}

#[test]
fn standalone_request_validation_accepts_valid_geometry() {
    validate_bridge_split_request(request()).expect("valid request");
}

#[test]
fn selected_radius_above_the_ceiling_is_rejected_without_a_source_mesh() {
    let mut oversized = request();
    oversized.disc_radius_mm = oversized.max_disc_radius_mm + 1.0;

    assert!(matches!(
        validate_bridge_split_request(oversized),
        Err(BridgeSplitError::InvalidRequest { .. })
    ));
}

#[test]
fn output_part_with_non_finite_normal_is_rejected() {
    let mut mesh = closed_cube();
    mesh.vertices[0].normal = [f32::NAN, 0.0, 0.0];

    assert!(matches!(
        validate_bridge_split_part(&mesh),
        Err(BridgeSplitError::Mesh(MeshEditError::MalformedMesh { .. }))
    ));
}

#[test]
fn separation_tolerance_stays_relative_for_tiny_parts() {
    let mut request = request();
    request.kerf_mm = 1.0e-19;
    let part = |x: f32| MeshEditBuffers {
        vertices: vec![EditVertex::at([x, 0.0, 0.0])],
        topology: MeshTopology::TriangleMesh,
        ..MeshEditBuffers::default()
    };

    validate_separation(&part(5.0e-20), &part(-5.0e-20), request)
        .expect("the parts meet the requested gap");
    assert!(matches!(
        validate_separation(&part(-5.0e-20), &part(5.0e-20), request),
        Err(BridgeSplitError::SeparationViolation { .. })
    ));
}
