use super::BridgeSplitRequest;
use super::operation::finite_f64_to_f32;
use crate::topology::{canonical_topology, indexed_topology, TopologyWeldPolicy};
use crate::topology_analysis::{connected_components, edge_incidence, topology_defects};
use crate::{validate_face_edit_buffers, BridgeSplitError, MeshEditBuffers, MeshEditError};
use glam::DVec3;

#[derive(Copy, Clone, Debug)]
pub(crate) struct NormalizedBridgeSplitRequest {
    pub(crate) center: glam::DVec3,
    pub(crate) normal: glam::DVec3,
    pub(crate) kerf_mm: f64,
    pub(crate) disc_radius_mm: f64,
    pub(crate) max_disc_radius_mm: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct PreparedBridgeSplit {
    pub(crate) request: NormalizedBridgeSplitRequest,
    pub(crate) topology: crate::topology::CanonicalTopology,
}

/// Validate that one separator-disc request targets a single closed, oriented,
/// manifold triangle mesh. Position seams are canonicalized for analysis only;
/// the source buffers and their color/UV payloads are never rewritten.
///
/// # Errors
/// Returns a typed [`BridgeSplitError`] for unsupported, malformed, open,
/// non-manifold, inconsistently oriented, or disconnected input.
pub fn validate_bridge_split(
    mesh: &MeshEditBuffers,
    request: BridgeSplitRequest,
) -> Result<(), BridgeSplitError> {
    prepare_bridge_split(mesh, request).map(|_| ())
}

/// Validate separator geometry independently from any source mesh.
///
/// Backend adapters must call this before selecting a clipping or CSG path so
/// every implementation enforces the same finite-disc safety ceiling. The
/// robust CSG disc type carries no radius ceiling of its own.
///
/// # Errors
/// Returns [`BridgeSplitError::InvalidRequest`] for non-finite, zero, or
/// out-of-range separator geometry.
pub fn validate_bridge_split_request(request: BridgeSplitRequest) -> Result<(), BridgeSplitError> {
    normalize_request(request).map(|_| ())
}

/// Validate one logical Bridge Split output part: one or more disconnected
/// components, each closed, consistently oriented and manifold, with no
/// invalid shell hidden by the grouping. Separate touching shells stay
/// distinct under valid indexed topology; position welding is retried when
/// indexed topology fails. Returns the edge-connected component count.
///
/// # Errors
/// Returns a typed [`BridgeSplitError`] for malformed, empty, open,
/// non-manifold, or inconsistently oriented geometry.
pub fn validate_bridge_split_part(mesh: &MeshEditBuffers) -> Result<usize, BridgeSplitError> {
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    if mesh.indices.is_empty() {
        return Err(BridgeSplitError::EmptyInput);
    }
    validate_vertex_attributes(mesh)?;
    let (_, components) = validate_closed_topology(mesh)?;
    Ok(components)
}

pub(crate) fn prepare_bridge_split(
    mesh: &MeshEditBuffers,
    request: BridgeSplitRequest,
) -> Result<PreparedBridgeSplit, BridgeSplitError> {
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    if mesh.indices.is_empty() {
        return Err(BridgeSplitError::EmptyInput);
    }
    // Normals are derived payload. The split operation repairs them on its
    // private working copy before clipping, so a stale or corrupt source
    // normal must not reject an otherwise usable dental surface.
    validate_vertex_positions_and_uvs(mesh)?;
    let request = normalize_request(request)?;
    let (topology, components) = validate_closed_topology(mesh)?;

    if components != 1 {
        return Err(BridgeSplitError::DisconnectedInput { components });
    }

    Ok(PreparedBridgeSplit { request, topology })
}

fn validate_closed_topology(
    mesh: &MeshEditBuffers,
) -> Result<(crate::topology::CanonicalTopology, usize), BridgeSplitError> {
    let position_topology = canonical_topology(mesh, TopologyWeldPolicy::PositionOnly)?;
    let collapsed_faces = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|face| {
            let [a, b, c] = [face[0], face[1], face[2]].map(|index| {
                glam::DVec3::from_array(mesh.vertices[index as usize].position.map(f64::from))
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
    topology: &crate::topology::CanonicalTopology,
) -> Result<usize, BridgeSplitError> {
    let incidence = edge_incidence(topology.indices());

    let degenerate_faces = degenerate_face_count(topology);
    if degenerate_faces > 0 {
        return Err(BridgeSplitError::DegenerateInput {
            faces: degenerate_faces,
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

fn degenerate_face_count(topology: &crate::topology::CanonicalTopology) -> usize {
    topology
        .indices()
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|face| face[0] == face[1] || face[1] == face[2] || face[2] == face[0])
        .count()
}

pub(crate) fn validate_vertex_attributes(mesh: &MeshEditBuffers) -> Result<(), BridgeSplitError> {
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

pub(crate) fn validate_vertex_positions_and_uvs(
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

pub(crate) fn normalize_request(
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

pub(super) fn validate_output(side: &'static str, mesh: &MeshEditBuffers) -> Result<(), BridgeSplitError> {
    validate_bridge_split_part(mesh)
        .map(|_| ())
        .map_err(|error| BridgeSplitError::InvalidOutput {
            side,
            reason: error.to_string(),
        })
}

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
