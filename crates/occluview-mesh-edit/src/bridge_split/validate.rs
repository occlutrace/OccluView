use glam::DVec3;

use crate::numeric::finite_f64_to_f32;
use super::BridgeSplitRequest;

use crate::topology::{canonical_topology, indexed_topology, CanonicalTopology, TopologyWeldPolicy};
use crate::topology_analysis::{connected_components, edge_incidence, topology_defects};
use crate::{validate_face_edit_buffers, BridgeSplitError, MeshEditBuffers, MeshEditError};

#[derive(Copy, Clone, Debug)]
pub(super) struct NormalizedBridgeSplitRequest {
    pub(super) center: DVec3,
    pub(super) normal: glam::DVec3,
    pub(super) kerf_mm: f64,
    pub(super) disc_radius_mm: f64,
    pub(super) max_disc_radius_mm: f64,
}

#[derive(Clone, Debug)]
pub(super) struct PreparedBridgeSplit {
    pub(super) request: NormalizedBridgeSplitRequest,
    pub(super) topology: CanonicalTopology,
}

/// Validate that one separator-disc request targets a single closed, oriented, manifold mesh.
///
/// # Errors
/// Returns [`BridgeSplitError`] for an invalid request, unsupported, empty, malformed,
/// degenerate, open, non-manifold or disconnected input.
pub fn validate_bridge_split(
    mesh: &MeshEditBuffers,
    request: BridgeSplitRequest,
) -> Result<(), BridgeSplitError> {
    prepare_bridge_split(mesh, request).map(|_| ())
}

/// Validate separator geometry without a source mesh. Backend adapters must call
/// this before choosing a clipping or CSG path; the CSG disc carries no radius ceiling.
///
/// # Errors
/// Returns [`BridgeSplitError::InvalidRequest`] for non-finite, zero or out-of-range geometry.
pub fn validate_bridge_split_request(request: BridgeSplitRequest) -> Result<(), BridgeSplitError> {
    normalize_request(request).map(|_| ())
}

/// Validate one Bridge Split output part: closed, oriented and manifold per component.
/// Returns the edge-connected component count.
///
/// # Errors
/// Returns [`BridgeSplitError`] for unsupported, malformed, empty, degenerate, open,
/// non-manifold or misoriented geometry.
pub fn validate_bridge_split_part(mesh: &MeshEditBuffers) -> Result<usize, BridgeSplitError> {
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    if mesh.indices.is_empty() {
        return Err(BridgeSplitError::EmptyInput);
    }
    validate_vertex_attributes(mesh)?;
    let (_, components) = validate_closed_topology(mesh)?;
    Ok(components)
}

/// Validate a closed target mesh and its request; returns the normalized request
/// and the canonical topology for clipping (indexed when closed and manifold,
/// position-welded otherwise).
pub(super) fn prepare_bridge_split(
    mesh: &MeshEditBuffers,
    request: BridgeSplitRequest,
) -> Result<PreparedBridgeSplit, BridgeSplitError> {
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    if mesh.indices.is_empty() {
        return Err(BridgeSplitError::EmptyInput);
    }
    // Normals are derived; the split repairs them on its working copy, so a stale source normal is not fatal.
    validate_vertex_positions_and_uvs(mesh)?;
    let request = normalize_request(request)?;
    let (topology, components) = validate_closed_topology(mesh)?;

    if components != 1 {
        return Err(BridgeSplitError::DisconnectedInput { components });
    }

    Ok(PreparedBridgeSplit { request, topology })
}

/// Precondition: `validate_face_edit_buffers` accepted `mesh`, so every index is in range.
fn validate_closed_topology(
    mesh: &MeshEditBuffers,
) -> Result<(CanonicalTopology, usize), BridgeSplitError> {
    let position_topology = canonical_topology(mesh, TopologyWeldPolicy::PositionOnly)?;
    let collapsed_faces = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|face| {
            let [a, b, c] = [face[0], face[1], face[2]].map(|index| {
                DVec3::from_array(mesh.vertices[index as usize].position.map(f64::from))
            });
            (b - a).cross(c - a).length_squared() == 0.0
        })
        .count();
    if collapsed_faces > 0 {
        return Err(BridgeSplitError::DegenerateInput {
            faces: collapsed_faces,
        });
    }

    let indexed = indexed_topology(mesh);
    if let Ok(components) = closed_manifold_component_count(&indexed) {
        return Ok((indexed, components));
    }

    let components = closed_manifold_component_count(&position_topology)?;
    Ok((position_topology, components))
}

fn closed_manifold_component_count(
    topology: &CanonicalTopology,
) -> Result<usize, BridgeSplitError> {
    let incidence = edge_incidence(topology.indices());

    let repeated_index_faces = repeated_index_face_count(topology);
    if repeated_index_faces > 0 {
        return Err(BridgeSplitError::DegenerateInput {
            faces: repeated_index_faces,
        });
    }

    let defects = topology_defects(topology.indices(), &incidence);
    let boundary_edges = defects.boundary_edges;
    let non_manifold_edges = defects.non_manifold_edges;
    let inconsistent_winding_edges = defects.inconsistent_winding_edges;
    let non_manifold_vertices = defects.non_manifold_vertices;
    if boundary_edges > 0
        || non_manifold_edges > 0
        || inconsistent_winding_edges > 0
        || non_manifold_vertices > 0
    {
        return Err(BridgeSplitError::OpenOrNonManifold {
            boundary_edges,
            non_manifold_edges,
            inconsistent_winding_edges,
            non_manifold_vertices,
        });
    }

    let components = connected_components(topology.indices(), &incidence)
        .members
        .len();
    Ok(components)
}

/// Faces with at least two identical vertex indices; zero-area faces with
/// distinct indices are rejected by `validate_closed_topology` before this check.
fn repeated_index_face_count(topology: &CanonicalTopology) -> usize {
    topology
        .indices()
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|face| face[0] == face[1] || face[1] == face[2] || face[2] == face[0])
        .count()
}

pub(super) fn validate_vertex_attributes(mesh: &MeshEditBuffers) -> Result<(), BridgeSplitError> {
    validate_vertex_positions_and_uvs(mesh)?;
    for (vertex_index, vertex) in mesh.vertices.iter().enumerate() {
        if !vertex.normal.into_iter().all(f32::is_finite) {
            return Err(MeshEditError::MalformedMesh {
                reason: format!("vertex {vertex_index} has a non-finite normal"),
            }
            .into());
        }
    }
    Ok(())
}

pub(super) fn validate_vertex_positions_and_uvs(
    mesh: &MeshEditBuffers,
) -> Result<(), BridgeSplitError> {
    for (vertex_index, vertex) in mesh.vertices.iter().enumerate() {
        if !vertex.position.into_iter().all(f32::is_finite) {
            return Err(MeshEditError::MalformedMesh {
                reason: format!("vertex {vertex_index} has a non-finite position"),
            }
            .into());
        }
        if !vertex.uv.into_iter().all(f32::is_finite) {
            return Err(MeshEditError::MalformedMesh {
                reason: format!("vertex {vertex_index} has a non-finite UV"),
            }
            .into());
        }
    }
    Ok(())
}

pub(super) fn normalize_request(
    request: BridgeSplitRequest,
) -> Result<NormalizedBridgeSplitRequest, BridgeSplitError> {
    if !request.center.is_finite() {
        return Err(invalid_request("disc center must be finite"));
    }
    let normal = request.normal.as_dvec3();
    if !request.normal.is_finite()
        || !normal.length_squared().is_finite()
        || normal.length_squared() <= f64::EPSILON
    {
        return Err(invalid_request("disc normal must be finite and non-zero"));
    }
    if !request.kerf_mm.is_finite() || request.kerf_mm <= 0.0 {
        return Err(invalid_request(
            "kerf_mm must be finite and greater than zero",
        ));
    }
    if !request.disc_radius_mm.is_finite() || request.disc_radius_mm <= 0.0 {
        return Err(invalid_request(
            "disc_radius_mm must be finite and greater than zero",
        ));
    }
    if !request.max_disc_radius_mm.is_finite() || request.max_disc_radius_mm <= 0.0 {
        return Err(invalid_request(
            "max_disc_radius_mm must be finite and greater than zero",
        ));
    }
    if request.disc_radius_mm > request.max_disc_radius_mm {
        return Err(invalid_request(
            "disc_radius_mm must not exceed max_disc_radius_mm",
        ));
    }

    Ok(NormalizedBridgeSplitRequest {
        center: request.center.as_dvec3(),
        normal: normal.normalize(),
        kerf_mm: f64::from(request.kerf_mm),
        disc_radius_mm: f64::from(request.disc_radius_mm),
        max_disc_radius_mm: f64::from(request.max_disc_radius_mm),
    })
}

fn invalid_request(reason: &str) -> BridgeSplitError {
    BridgeSplitError::InvalidRequest {
        reason: reason.to_string(),
    }
}

pub(super) fn validate_output(
    side: &'static str,
    mesh: &MeshEditBuffers,
) -> Result<(), BridgeSplitError> {
    validate_bridge_split_part(mesh)
        .map(|_| ())
        .map_err(|error| BridgeSplitError::InvalidOutput {
            side,
            reason: error.to_string(),
        })
}

/// Check that the gap between the two parts reaches `kerf_mm` within a position
/// tolerance. Precondition: `request` was accepted by `normalize_request`.
pub(super) fn validate_separation(
    part_a: &MeshEditBuffers,
    part_b: &MeshEditBuffers,
    request: BridgeSplitRequest,
) -> Result<(), BridgeSplitError> {
    let center = request.center.as_dvec3();
    let normal = request.normal.as_dvec3().normalize();
    let positive_min = projected_min(part_a, center, normal);
    let negative_max = projected_max(part_b, center, normal);
    let observed = positive_min - negative_max;
    let tolerance = local_resolution_tolerance(part_a, part_b);
    if observed + tolerance < f64::from(request.kerf_mm) {
        return Err(BridgeSplitError::SeparationViolation {
            observed_mm: finite_f64_to_f32(observed.max(0.0)),
            requested_mm: request.kerf_mm,
        });
    }
    Ok(())
}

/// Gap-comparison tolerance in millimeters for `f32` vertex positions:
/// `8 * f32::EPSILON` times the larger of the combined bounding diagonal and
/// 1 mm, plus `1.0e-7` mm.
fn local_resolution_tolerance(part_a: &MeshEditBuffers, part_b: &MeshEditBuffers) -> f64 {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for vertex in part_a.vertices.iter().chain(&part_b.vertices) {
        let position = DVec3::from_array(vertex.position.map(f64::from));
        min = min.min(position);
        max = max.max(position);
    }
    let local_scale = (max - min).length().max(1.0);
    local_scale * (8.0 * f64::from(f32::EPSILON)) + 1.0e-7
}

fn projected_min(mesh: &MeshEditBuffers, center: DVec3, normal: DVec3) -> f64 {
    mesh.vertices
        .iter()
        .map(|vertex| (DVec3::from_array(vertex.position.map(f64::from)) - center).dot(normal))
        .fold(f64::INFINITY, f64::min)
}

fn projected_max(mesh: &MeshEditBuffers, center: DVec3, normal: DVec3) -> f64 {
    mesh.vertices
        .iter()
        .map(|vertex| (DVec3::from_array(vertex.position.map(f64::from)) - center).dot(normal))
        .fold(f64::NEG_INFINITY, f64::max)
}
