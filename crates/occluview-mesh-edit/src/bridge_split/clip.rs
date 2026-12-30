//! Clip bridge meshes and surfaces by the separator slab and record cut lineage.

use std::collections::{HashMap, HashSet};

use glam::DVec3;

use super::attributes::{VertexAttributeKey, interpolate_vertex};
use super::lineage::{ClipProvenance, SourceLineage, VertexLineage, build_source_lineage};
use super::validate::{NormalizedBridgeSplitRequest, normalize_request, prepare_bridge_split};
use crate::model::numeric::finite_f64_to_f32;
use crate::topology::{
    CanonicalTopology, TopologyWeldPolicy, canonical_position_key, canonical_topology,
};
use crate::{
    BridgeSplitError, BridgeSplitReport, BridgeSplitRequest, EditVertex, MeshEditBuffers,
    MeshEditError, MeshTopology, validate_face_edit_buffers,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct IntersectionKey {
    edge: (u32, u32),
    endpoint_attributes: (VertexAttributeKey, VertexAttributeKey),
}

#[derive(Copy, Clone, Debug)]
enum VertexOrigin {
    Source(u32),
    Intersection(IntersectionKey),
}

#[derive(Copy, Clone, Debug)]
struct ClipVertex {
    vertex: EditVertex,
    position: DVec3,
    origin: VertexOrigin,
    lineage: VertexLineage,
    on_plane: bool,
}

#[derive(Copy, Clone, Debug)]
struct ClipPlaneSpec {
    request: NormalizedBridgeSplitRequest,
    offset: f64,
    keep_positive: bool,
    epsilon: f64,
}

#[derive(Copy, Clone, Debug)]
struct CutFrame {
    request: NormalizedBridgeSplitRequest,
    half_kerf: f64,
    epsilon: f64,
    required_radius: f64,
}

#[derive(Clone, Copy)]
struct FaceLineage<'a> {
    source: &'a [u32],
    canonical_indices: &'a [u32],
    corners: &'a [VertexLineage],
    edge_lineages: &'a [VertexLineage],
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum PlaneClass {
    Inside,
    OnPlane,
    Outside,
}

/// Two uncapped clip halves with their cut edges, source lineage and pre-cap report.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct OpenBridgeSplit {
    pub(super) part_a: MeshEditBuffers,
    pub(super) part_b: MeshEditBuffers,
    pub(super) part_a_cut_edges: Vec<[u32; 2]>,
    pub(super) part_b_cut_edges: Vec<[u32; 2]>,
    pub(super) part_a_provenance: ClipProvenance,
    pub(super) part_b_provenance: ClipProvenance,
    pub(super) report: BridgeSplitReport,
}

struct PartBuilder {
    vertices: Vec<EditVertex>,
    indices: Vec<u32>,
    cut_edges: Vec<[u32; 2]>,
    corner_lineages: Vec<VertexLineage>,
    cut_edge_lineages: Vec<[VertexLineage; 2]>,
    source_vertices: Vec<Option<u32>>,
    intersections: HashMap<IntersectionKey, u32>,
    sliver_height_mm: f64,
}

impl PartBuilder {
    fn new(source_vertex_count: usize, sliver_height_mm: f64) -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            cut_edges: Vec::new(),
            corner_lineages: Vec::new(),
            cut_edge_lineages: Vec::new(),
            source_vertices: vec![None; source_vertex_count],
            intersections: HashMap::new(),
            sliver_height_mm,
        }
    }

    /// Fan-triangulates the polygon, records on-plane segments as cut edges, drops slivers.
    fn emit_polygon(&mut self, polygon: &[ClipVertex]) -> Result<(), BridgeSplitError> {
        if polygon.len() < 3 {
            return Ok(());
        }
        let mut output_indices = Vec::with_capacity(polygon.len());
        for &vertex in polygon {
            output_indices.push(self.index_for(vertex)?);
        }

        for local in 0..polygon.len() {
            let next = (local + 1) % polygon.len();
            if polygon[local].on_plane
                && polygon[next].on_plane
                && output_indices[local] != output_indices[next]
            {
                self.cut_edges
                    .push([output_indices[local], output_indices[next]]);
                self.cut_edge_lineages
                    .push([polygon[local].lineage, polygon[next].lineage]);
            }
        }

        for local in 1..polygon.len() - 1 {
            let triangle = [
                output_indices[0],
                output_indices[local],
                output_indices[local + 1],
            ];
            if triangle[0] == triangle[1]
                || triangle[1] == triangle[2]
                || triangle[2] == triangle[0]
            {
                continue;
            }
            let a = polygon[0].position;
            let b = polygon[local].position;
            let c = polygon[local + 1].position;
            let max_edge_sq = (b - a)
                .length_squared()
                .max((c - b).length_squared())
                .max((a - c).length_squared());
            let cross_sq = (b - a).cross(c - a).length_squared();
            if cross_sq <= max_edge_sq * self.sliver_height_mm * self.sliver_height_mm {
                continue;
            }
            self.indices.extend(triangle);
            self.corner_lineages.extend([
                polygon[0].lineage,
                polygon[local].lineage,
                polygon[local + 1].lineage,
            ]);
        }
        Ok(())
    }

    fn index_for(&mut self, vertex: ClipVertex) -> Result<u32, BridgeSplitError> {
        match vertex.origin {
            VertexOrigin::Source(source) => {
                let slot = self
                    .source_vertices
                    .get_mut(source as usize)
                    .ok_or_else(|| MeshEditError::MalformedMesh {
                        reason: "bridge split source vertex is out of range".to_string(),
                    })?;
                if let Some(existing) = *slot {
                    return Ok(existing);
                }
                let index = push_vertex(&mut self.vertices, vertex.vertex)?;
                *slot = Some(index);
                Ok(index)
            }
            VertexOrigin::Intersection(key) => {
                if let Some(&existing) = self.intersections.get(&key) {
                    return Ok(existing);
                }
                let index = push_vertex(&mut self.vertices, vertex.vertex)?;
                self.intersections.insert(key, index);
                Ok(index)
            }
        }
    }

    fn finish(self) -> (MeshEditBuffers, Vec<[u32; 2]>, ClipProvenance) {
        let position_key =
            |index: u32| canonical_position_key(self.vertices[index as usize].position);
        let mut triangle_edges = HashSet::with_capacity(self.indices.len());
        for triangle in self.indices.as_chunks::<3>().0 {
            for corner in 0..3 {
                triangle_edges.insert((
                    position_key(triangle[corner]),
                    position_key(triangle[(corner + 1) % 3]),
                ));
            }
        }
        let mut cut_edges = Vec::with_capacity(self.cut_edges.len());
        let mut cut_edge_lineages = Vec::with_capacity(self.cut_edge_lineages.len());
        for (edge, lineage) in self.cut_edges.into_iter().zip(self.cut_edge_lineages) {
            // Only boundary edges of the emitted triangles belong to the cut rim.
            if !triangle_edges.contains(&(position_key(edge[1]), position_key(edge[0]))) {
                cut_edges.push(edge);
                cut_edge_lineages.push(lineage);
            }
        }
        (
            MeshEditBuffers {
                vertices: self.vertices,
                indices: self.indices,
                topology: MeshTopology::TriangleMesh,
            },
            cut_edges,
            ClipProvenance {
                corner_lineages: self.corner_lineages,
                cut_edge_lineages,
            },
        )
    }
}

/// Clip a closed, oriented, single-component manifold into its positive and negative parts
/// with source lineage. Validates the request and input; uses indexed topology when it is
/// closed and manifold, else a position-welded topology. Fails on a missed or tangent cut,
/// a disc above the limit or below the required radius.
pub(super) fn clip_bridge_open(
    mesh: &MeshEditBuffers,
    request: BridgeSplitRequest,
) -> Result<OpenBridgeSplit, BridgeSplitError> {
    let prepared = prepare_bridge_split(mesh, request)?;
    clip_with_prepared_topology(mesh, prepared.request, prepared.topology)
}

/// Clip any triangle mesh surface into its positive and negative parts with source lineage.
/// Validates the request and face buffers and welds vertices by position for topology; no
/// caps are added. Fails on a missed or tangent cut, a disc above the limit or below the
/// required radius.
pub(super) fn clip_bridge_surface_open(
    mesh: &MeshEditBuffers,
    request: BridgeSplitRequest,
) -> Result<OpenBridgeSplit, BridgeSplitError> {
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    let normalized = normalize_request(request)?;
    let topology = canonical_topology(mesh, TopologyWeldPolicy::PositionOnly)?;
    clip_with_prepared_topology(mesh, normalized, topology)
}

fn clip_with_prepared_topology(
    mesh: &MeshEditBuffers,
    normalized: NormalizedBridgeSplitRequest,
    topology: CanonicalTopology,
) -> Result<OpenBridgeSplit, BridgeSplitError> {
    let frame = cut_frame(mesh, normalized)?;
    let sliver_height_mm = frame.epsilon;
    let source_lineage = build_source_lineage(&topology)?;
    let mut part_a = PartBuilder::new(mesh.vertices.len(), sliver_height_mm);
    let mut part_b = PartBuilder::new(mesh.vertices.len(), sliver_height_mm);
    clip_faces(mesh, &frame, &source_lineage, &mut part_a, &mut part_b)?;

    let (positive_mesh, positive_cut_edges, positive_provenance) = part_a.finish();
    let (negative_mesh, negative_cut_edges, negative_provenance) = part_b.finish();
    if positive_mesh.indices.is_empty()
        || negative_mesh.indices.is_empty()
        || positive_cut_edges.is_empty()
        || negative_cut_edges.is_empty()
    {
        return Err(BridgeSplitError::TangentContact);
    }
    let report = BridgeSplitReport {
        input_triangles: mesh.triangle_count(),
        part_a_triangles: positive_mesh.triangle_count(),
        part_b_triangles: negative_mesh.triangle_count(),
        kerf_mm: finite_f64_to_f32(frame.request.kerf_mm),
        disc_radius_mm: finite_f64_to_f32(frame.request.disc_radius_mm),
        required_disc_radius_mm: finite_f64_to_f32(frame.required_radius),
        part_a_cut_loops: 0,
        part_b_cut_loops: 0,
        parts_closed: false,
    };
    Ok(OpenBridgeSplit {
        part_a: positive_mesh,
        part_b: negative_mesh,
        part_a_cut_edges: positive_cut_edges,
        part_b_cut_edges: negative_cut_edges,
        part_a_provenance: positive_provenance,
        part_b_provenance: negative_provenance,
        report,
    })
}

fn cut_frame(
    mesh: &MeshEditBuffers,
    request: NormalizedBridgeSplitRequest,
) -> Result<CutFrame, BridgeSplitError> {
    let half_kerf = request.kerf_mm * 0.5;
    let epsilon = snap_epsilon(mesh, request.kerf_mm);
    let signed_distances: Vec<f64> = mesh
        .vertices
        .iter()
        .map(|vertex| signed_distance(vertex.position, request))
        .collect();
    let min_distance = signed_distances
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    let max_distance = signed_distances
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    if max_distance < -half_kerf - epsilon || min_distance > half_kerf + epsilon {
        return Err(BridgeSplitError::NoIntersection);
    }
    if max_distance <= half_kerf + epsilon || min_distance >= -half_kerf - epsilon {
        return Err(BridgeSplitError::TangentContact);
    }

    let required_radius = required_disc_radius(mesh, request, half_kerf, epsilon);
    if required_radius > request.max_disc_radius_mm + epsilon {
        return Err(BridgeSplitError::DiscLimitExceeded {
            required_radius_mm: finite_f64_to_f32(required_radius),
            max_radius_mm: finite_f64_to_f32(request.max_disc_radius_mm),
        });
    }
    if request.disc_radius_mm + epsilon < required_radius {
        return Err(BridgeSplitError::DiscTooSmall {
            disc_radius_mm: finite_f64_to_f32(request.disc_radius_mm),
            required_radius_mm: finite_f64_to_f32(required_radius),
        });
    }

    Ok(CutFrame {
        request,
        half_kerf,
        epsilon,
        required_radius,
    })
}

fn clip_faces(
    mesh: &MeshEditBuffers,
    frame: &CutFrame,
    lineage: &SourceLineage<'_>,
    part_a: &mut PartBuilder,
    part_b: &mut PartBuilder,
) -> Result<(), BridgeSplitError> {
    for (triangle, source_face) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let face = FaceLineage {
            source: source_face,
            canonical_indices: &lineage.canonical_indices[triangle * 3..triangle * 3 + 3],
            corners: &lineage.corners[triangle * 3..triangle * 3 + 3],
            edge_lineages: &lineage.edge_lineages[triangle * 3..triangle * 3 + 3],
        };
        let positive = clip_triangle(
            mesh,
            face,
            ClipPlaneSpec {
                request: frame.request,
                offset: frame.half_kerf,
                keep_positive: true,
                epsilon: frame.epsilon,
            },
        )?;
        let negative = clip_triangle(
            mesh,
            face,
            ClipPlaneSpec {
                request: frame.request,
                offset: -frame.half_kerf,
                keep_positive: false,
                epsilon: frame.epsilon,
            },
        )?;
        part_a.emit_polygon(&positive)?;
        part_b.emit_polygon(&negative)?;
    }
    Ok(())
}

/// A face lying in the plane bounds material on one side only. Facing the kept side, that
/// material is the removed one, so the face goes with it.
fn bounds_removed_material(corners: [DVec3; 3], plane: ClipPlaneSpec) -> bool {
    let lies_in_plane = corners.iter().all(|&corner| {
        let distance = plane_distance(corner, plane.request, plane.offset);
        classify(distance, plane.keep_positive, plane.epsilon) == PlaneClass::OnPlane
    });
    let [a, b, c] = corners;
    lies_in_plane && ((b - a).cross(c - a).dot(plane.request.normal) > 0.0) == plane.keep_positive
}

fn clip_triangle(
    mesh: &MeshEditBuffers,
    face: FaceLineage<'_>,
    plane: ClipPlaneSpec,
) -> Result<Vec<ClipVertex>, BridgeSplitError> {
    let mut input = Vec::with_capacity(3);
    for corner in 0..3 {
        let source = face.source[corner];
        let value =
            *mesh
                .vertices
                .get(source as usize)
                .ok_or_else(|| MeshEditError::MalformedMesh {
                    reason: "bridge split triangle references a missing vertex".to_string(),
                })?;
        input.push((
            ClipVertex {
                vertex: value,
                position: DVec3::from_array(value.position.map(f64::from)),
                origin: VertexOrigin::Source(source),
                lineage: face.corners[corner],
                on_plane: false,
            },
            face.canonical_indices[corner],
        ));
    }

    if bounds_removed_material([0, 1, 2].map(|corner| input[corner].0.position), plane) {
        return Ok(Vec::new());
    }

    let mut output = Vec::with_capacity(4);
    for edge in 0..3 {
        let (first, first_canonical) = input[edge];
        let (second, second_canonical) = input[(edge + 1) % 3];
        let first_distance = plane_distance(first.position, plane.request, plane.offset);
        let second_distance = plane_distance(second.position, plane.request, plane.offset);
        let first_class = classify(first_distance, plane.keep_positive, plane.epsilon);
        let second_class = classify(second_distance, plane.keep_positive, plane.epsilon);

        if first_class != PlaneClass::Outside {
            let mut kept = first;
            if first_class == PlaneClass::OnPlane {
                kept.position -= plane.request.normal * first_distance;
                kept.vertex.position = kept.position.as_vec3().to_array();
                kept.on_plane = true;
            }
            push_distinct(&mut output, kept, plane.epsilon);
        }
        if strict_crossing(first_class, second_class) {
            let denominator = first_distance - second_distance;
            if denominator.abs().is_nan() || denominator == 0.0 {
                continue;
            }
            let t = (first_distance / denominator).clamp(0.0, 1.0);
            let mut position = first.position.lerp(second.position, t);
            let residual = plane_distance(position, plane.request, plane.offset);
            position -= plane.request.normal * residual;
            let key = intersection_key(
                first_canonical,
                second_canonical,
                first.vertex,
                second.vertex,
            );
            push_distinct(
                &mut output,
                ClipVertex {
                    vertex: interpolate_vertex(first.vertex, second.vertex, t, position),
                    position,
                    origin: VertexOrigin::Intersection(key),
                    lineage: face.edge_lineages[edge],
                    on_plane: true,
                },
                plane.epsilon,
            );
        }
    }
    remove_closing_duplicate(&mut output, plane.epsilon);
    Ok(output)
}

/// Canonical edge and payloads in canonical order; payload-distinct intersections stay separate.
fn intersection_key(
    first_canonical: u32,
    second_canonical: u32,
    first: EditVertex,
    second: EditVertex,
) -> IntersectionKey {
    if first_canonical < second_canonical {
        IntersectionKey {
            edge: (first_canonical, second_canonical),
            endpoint_attributes: (first.into(), second.into()),
        }
    } else {
        IntersectionKey {
            edge: (second_canonical, first_canonical),
            endpoint_attributes: (second.into(), first.into()),
        }
    }
}

/// Disc radius covering every clipped slab polygon: largest distance from the request center
/// in the plane perpendicular to the separator normal, plus
/// `(kerf_mm / 2).clamp(0.01, 0.25)` millimeters.
fn required_disc_radius(
    mesh: &MeshEditBuffers,
    request: NormalizedBridgeSplitRequest,
    half_kerf: f64,
    epsilon: f64,
) -> f64 {
    let mut radial_extent = 0.0_f64;
    for face in mesh.indices.as_chunks::<3>().0 {
        let mut polygon: Vec<DVec3> = face
            .iter()
            .map(|&index| DVec3::from_array(mesh.vertices[index as usize].position.map(f64::from)))
            .collect();
        polygon = clip_position_polygon(&polygon, request, -half_kerf, true, epsilon);
        polygon = clip_position_polygon(&polygon, request, half_kerf, false, epsilon);
        for position in polygon {
            let relative = position - request.center;
            let radial = relative - request.normal * relative.dot(request.normal);
            radial_extent = radial_extent.max(radial.length());
        }
    }
    let margin = (request.kerf_mm * 0.5).clamp(0.01, 0.25);
    radial_extent + margin
}

fn clip_position_polygon(
    input: &[DVec3],
    request: NormalizedBridgeSplitRequest,
    plane_offset: f64,
    keep_positive: bool,
    epsilon: f64,
) -> Vec<DVec3> {
    if input.is_empty() {
        return Vec::new();
    }
    let mut output = Vec::with_capacity(input.len() + 1);
    for edge in 0..input.len() {
        let first = input[edge];
        let second = input[(edge + 1) % input.len()];
        let first_distance = plane_distance(first, request, plane_offset);
        let second_distance = plane_distance(second, request, plane_offset);
        let first_class = classify(first_distance, keep_positive, epsilon);
        let second_class = classify(second_distance, keep_positive, epsilon);
        if first_class != PlaneClass::Outside {
            let kept = if first_class == PlaneClass::OnPlane {
                first - request.normal * first_distance
            } else {
                first
            };
            push_position_distinct(&mut output, kept, epsilon);
        }
        if strict_crossing(first_class, second_class) {
            let denominator = first_distance - second_distance;
            if denominator.abs() > 0.0 {
                let t = (first_distance / denominator).clamp(0.0, 1.0);
                let mut position = first.lerp(second, t);
                position -= request.normal * plane_distance(position, request, plane_offset);
                push_position_distinct(&mut output, position, epsilon);
            }
        }
    }
    if output.len() > 1
        && output
            .first()
            .zip(output.last())
            .is_some_and(|(first, last)| first.distance_squared(*last) <= epsilon * epsilon)
    {
        output.pop();
    }
    output
}

fn signed_distance(position: [f32; 3], request: NormalizedBridgeSplitRequest) -> f64 {
    (DVec3::from_array(position.map(f64::from)) - request.center).dot(request.normal)
}

fn plane_distance(position: DVec3, request: NormalizedBridgeSplitRequest, offset: f64) -> f64 {
    (position - request.center).dot(request.normal) - offset
}

fn classify(distance: f64, keep_positive: bool, epsilon: f64) -> PlaneClass {
    if distance.abs() <= epsilon {
        PlaneClass::OnPlane
    } else if (keep_positive && distance > 0.0) || (!keep_positive && distance < 0.0) {
        PlaneClass::Inside
    } else {
        PlaneClass::Outside
    }
}

fn strict_crossing(first: PlaneClass, second: PlaneClass) -> bool {
    matches!(
        (first, second),
        (PlaneClass::Inside, PlaneClass::Outside) | (PlaneClass::Outside, PlaneClass::Inside)
    )
}

fn push_distinct(output: &mut Vec<ClipVertex>, vertex: ClipVertex, epsilon: f64) {
    if output
        .last()
        .is_none_or(|last| last.position.distance_squared(vertex.position) > epsilon * epsilon)
    {
        output.push(vertex);
    }
}

fn remove_closing_duplicate(output: &mut Vec<ClipVertex>, epsilon: f64) {
    if output.len() > 1
        && output
            .first()
            .zip(output.last())
            .is_some_and(|(first, last)| {
                first.position.distance_squared(last.position) <= epsilon * epsilon
            })
    {
        output.pop();
    }
}

fn push_position_distinct(output: &mut Vec<DVec3>, position: DVec3, epsilon: f64) {
    if output
        .last()
        .is_none_or(|last| last.distance_squared(position) > epsilon * epsilon)
    {
        output.push(position);
    }
}

fn push_vertex(vertices: &mut Vec<EditVertex>, vertex: EditVertex) -> Result<u32, MeshEditError> {
    let index = u32::try_from(vertices.len()).map_err(|_| MeshEditError::MalformedMesh {
        reason: "bridge split output vertex count exceeds u32::MAX".to_string(),
    })?;
    vertices.push(vertex);
    Ok(index)
}

/// On-plane snap tolerance in millimeters: max(bounding-box diagonal, 1) times `8 * f32::EPSILON`,
/// raised to at least `64 * f64::EPSILON`, capped at 5 % of the kerf; the cap wins below the floor.
fn snap_epsilon(mesh: &MeshEditBuffers, kerf_mm: f64) -> f64 {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for vertex in &mesh.vertices {
        let position = DVec3::from_array(vertex.position.map(f64::from));
        min = min.min(position);
        max = max.max(position);
    }
    let scale = (max - min).length().max(1.0);
    (scale * (8.0 * f64::from(f32::EPSILON)))
        .max(f64::EPSILON * 64.0)
        .min(kerf_mm * 0.05)
}
