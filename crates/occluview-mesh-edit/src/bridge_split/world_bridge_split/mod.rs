//! World-space bridge splitting over core scenes, with robust fallback.

use std::sync::Arc;

use glam::{Affine3A, DAffine3, DMat3, DVec3, Vec3};
use occluview_core::{CoreError, Mesh};
use thiserror::Error;

use crate::ops::core_adapter::{
    mesh_edit_buffers_from_mesh, mesh_from_edit_buffers_named_preserving_texture,
};
#[cfg(feature = "robust-csg")]
use crate::robust::PreparedRobustSolid;
use crate::{
    BridgeSplitError, BridgeSplitReport, BridgeSplitRequest, MeshEditBuffers, MeshEditOptions,
    RepairOptions, RepairReport, fill_holes, repair_mesh, split_bridge, split_bridge_surface,
    validate_bridge_split, validate_bridge_split_part, validate_bridge_split_request,
};

#[cfg(feature = "robust-csg")]
mod robust;

const MAX_AUTOMATIC_IMPORT_RIM_EDGES: usize = 32;

const MAX_AUTOMATIC_IMPORT_RIM_PERIMETER_MM: f32 = 2.0;

const MIN_RESTORED_GAP_RELATIVE_TOLERANCE: f64 = 1.0e-3;

const MAX_RESTORED_GAP_RELATIVE_TOLERANCE: f64 = 1.0e-2;

/// Two local-space meshes produced by one world-space separator disc.
#[derive(Clone, Debug)]
pub struct CoreBridgeSplitResult {
    /// Positive-normal side.
    pub part_a: Mesh,
    /// Negative-normal side.
    pub part_b: Mesh,
    /// Counts, disc radii, cut loops and closure state from the split kernel.
    pub report: BridgeSplitReport,
}

/// A cached Bridge Split source plus its optional prepared solid.
#[derive(Clone, Debug)]
pub struct PreparedBridgeSplitSource {
    source: Arc<Mesh>,
    #[cfg(feature = "robust-csg")]
    robust: Option<Arc<PreparedRobustSolid>>,
}

/// Core adaptation failures; reasons carry no geometry.
#[derive(Debug, Error)]
pub enum CoreBridgeSplitError {
    /// Layer-to-world transform rejected before splitting.
    #[error("invalid layer transform: {reason}")]
    InvalidTransform {
        /// Why the transform was rejected.
        reason: String,
    },

    /// Coordinate or normal could not be converted without loss.
    #[error("bridge split transform conversion failed: {reason}")]
    Conversion {
        /// Which value failed and why.
        reason: String,
    },

    /// Split kernel rejected the input or the request.
    #[error(transparent)]
    Kernel(#[from] BridgeSplitError),

    /// A core mesh operation failed.
    #[error(transparent)]
    Core(#[from] CoreError),

    /// Robust CSG fallback failed.
    #[error("bridge split robust CSG fallback failed: {reason}")]
    RobustCsg {
        /// Failure reported by the fallback.
        reason: String,
    },
}

/// Prepare and cache placement-independent Bridge Split work for a source stored in
/// millimeters; a source that normalizes to neither form returns unchanged for the surface
/// fallback.
///
/// # Errors
/// Returns a normalization error that cannot be treated as surface-split input.
pub fn prepare_bridge_split_source(
    source: Arc<Mesh>,
) -> Result<PreparedBridgeSplitSource, CoreBridgeSplitError> {
    prepare_with_rim_limit(source, MAX_AUTOMATIC_IMPORT_RIM_PERIMETER_MM)
}

fn prepare_with_rim_limit(
    source: Arc<Mesh>,
    max_rim_perimeter: f32,
) -> Result<PreparedBridgeSplitSource, CoreBridgeSplitError> {
    #[cfg(feature = "robust-csg")]
    if robust::supports(&source) {
        if let Ok(robust) = robust::prepare(&source) {
            return Ok(PreparedBridgeSplitSource {
                source,
                robust: Some(Arc::new(robust)),
            });
        }

        let source =
            match normalize_bridge_split_input_with_policy(&source, max_rim_perimeter, true) {
                Ok(normalized) => normalized.map_or(source, Arc::new),
                // An open or unrepairable surface is still valid surface-split input.
                Err(CoreBridgeSplitError::Kernel(_) | CoreBridgeSplitError::Core(_)) => source,
                Err(error) => return Err(error),
            };
        let robust = robust::prepare(&source).ok().map(Arc::new);
        if robust.is_none() {
            let source = match normalized_source(Arc::clone(&source), max_rim_perimeter) {
                Ok(normalized) => normalized,
                Err(CoreBridgeSplitError::Kernel(_) | CoreBridgeSplitError::Core(_)) => source,
                Err(error) => return Err(error),
            };
            return Ok(PreparedBridgeSplitSource {
                source,
                robust: None,
            });
        }
        return Ok(PreparedBridgeSplitSource { source, robust });
    }

    let source = match normalized_source(Arc::clone(&source), max_rim_perimeter) {
        Ok(normalized) => normalized,
        Err(CoreBridgeSplitError::Kernel(_) | CoreBridgeSplitError::Core(_)) => source,
        Err(error) => return Err(error),
    };
    Ok(PreparedBridgeSplitSource {
        source,
        #[cfg(feature = "robust-csg")]
        robust: None,
    })
}

fn normalized_source(
    source: Arc<Mesh>,
    max_rim_perimeter: f32,
) -> Result<Arc<Mesh>, CoreBridgeSplitError> {
    normalize_bridge_split_input_with_policy(&source, max_rim_perimeter, false)
        .map(|normalized| normalized.map_or(source, Arc::new))
}

/// Prepare one imported mesh stored in millimeters for a Bridge Split session: `Ok(None)` for
/// healthy input, `Ok(Some(mesh))` for repaired input.
///
/// # Errors
/// Returns the validation or repair error when the input cannot be normalized to a
/// valid split mesh.
pub fn normalize_bridge_split_input(source: &Mesh) -> Result<Option<Mesh>, CoreBridgeSplitError> {
    normalize_bridge_split_input_with_policy(source, MAX_AUTOMATIC_IMPORT_RIM_PERIMETER_MM, false)
}

fn normalize_bridge_split_input_with_policy(
    source: &Mesh,
    max_rim_perimeter: f32,
    allow_multiple_components: bool,
) -> Result<Option<Mesh>, CoreBridgeSplitError> {
    let buffers = mesh_edit_buffers_from_mesh(source);
    let request = input_preflight_request();
    let input_error = match validate_bridge_split(&buffers, request) {
        Ok(()) => return Ok(None),
        Err(error) if input_error_can_be_normalized(&error) => error,
        Err(error) => return Err(error.into()),
    };

    let repaired = repair_mesh(
        &buffers,
        RepairOptions {
            // Hole capping happens below with both an edge and mm limit.
            tiny_hole_max_edges: 1,
            exact_weld_only: true,
            // A valid closed shell is never debris; explicit Repair owns that policy.
            debris_face_fraction: 0.0,
            debris_diameter_fraction: 0.0,
            ..RepairOptions::default()
        },
    )
    .map_err(|error| CoreBridgeSplitError::Core(CoreError::Geometry(error.to_string())))?;
    if !repair_report_is_safe_for_bridge_split(&repaired.report) {
        return Err(input_error.into());
    }
    let filled = fill_small_import_rims(&repaired.mesh, max_rim_perimeter)?;
    let valid = if allow_multiple_components {
        validate_bridge_split_request(request)
            .and_then(|()| validate_bridge_split_part(&filled).map(|_| ()))
    } else {
        validate_bridge_split(&filled, request)
    };
    if valid.is_err() {
        return Err(input_error.into());
    }

    mesh_from_edit_buffers_named_preserving_texture(
        source,
        filled,
        source.name().map(str::to_owned),
    )
    .map(Some)
    .map_err(Into::into)
}

/// Apply a circular separator disc to one locally stored mesh; both parts come back in
/// source-local coordinates. World space is in millimeters, so a scaled `transform` also
/// scales the rim perimeter the import normalization may close.
///
/// # Errors
/// Returns an error on a bad request, a failed split or an unrepresentable result.
pub fn bridge_split_mesh_in_world(
    source: &Mesh,
    transform: Affine3A,
    request: BridgeSplitRequest,
) -> Result<CoreBridgeSplitResult, CoreBridgeSplitError> {
    validate_bridge_split_request(request)?;
    validate_transform(transform)?;
    let matrix = transform.matrix3;
    let mm_per_local = matrix
        .x_axis
        .length()
        .max(matrix.y_axis.length())
        .max(matrix.z_axis.length());
    let prepared = prepare_with_rim_limit(
        Arc::new(source.clone()),
        MAX_AUTOMATIC_IMPORT_RIM_PERIMETER_MM / mm_per_local,
    )?;
    bridge_split_prepared_mesh_in_world(&prepared, transform, request)
}

/// Apply one world-space separator placement to a cached prepared source.
///
/// # Errors
/// Returns an error on a bad request, a failed split or an unrepresentable result.
pub fn bridge_split_prepared_mesh_in_world(
    prepared: &PreparedBridgeSplitSource,
    transform: Affine3A,
    request: BridgeSplitRequest,
) -> Result<CoreBridgeSplitResult, CoreBridgeSplitError> {
    let affine = validate_transform(transform)?;
    validate_bridge_split_request(request)?;
    let source = prepared.source.as_ref();

    #[cfg(feature = "robust-csg")]
    if let Some(robust) = prepared.robust.as_deref() {
        match robust::split(robust, source, affine, request) {
            Ok(result) => return Ok(result),
            Err(robust_error) => {
                // The direct result is finite-disc equivalent: the clipper proves the slab fits.
                return match bridge_split_mesh_fast(source, affine, request) {
                    Ok(result) => Ok(result),
                    Err(_) => {
                        bridge_split_mesh_surface(source, affine, request).map_err(|_| robust_error)
                    }
                };
            }
        }
    }

    match bridge_split_mesh_fast(source, affine, request) {
        Ok(result) => Ok(result),
        Err(fast_error) => {
            bridge_split_mesh_surface(source, affine, request).map_err(|_| fast_error)
        }
    }
}

fn bridge_split_mesh_fast(
    source: &Mesh,
    affine: DAffine3,
    request: BridgeSplitRequest,
) -> Result<CoreBridgeSplitResult, CoreBridgeSplitError> {
    bridge_split_mesh_world(
        source,
        affine,
        request,
        WorldSplitPlan {
            position_label: "world-relative position",
            kernel: |centered: &MeshEditBuffers, centered_request: BridgeSplitRequest| {
                let split = split_bridge(centered, centered_request)?;
                Ok(SplitParts {
                    part_a: split.part_a,
                    part_b: split.part_b,
                    report: split.report,
                })
            },
            validate: |part_a: &MeshEditBuffers, part_b: &MeshEditBuffers| {
                validate_restored_result(part_a, part_b, affine, request)
            },
        },
    )
}

fn bridge_split_mesh_surface(
    source: &Mesh,
    affine: DAffine3,
    request: BridgeSplitRequest,
) -> Result<CoreBridgeSplitResult, CoreBridgeSplitError> {
    bridge_split_mesh_world(
        source,
        affine,
        request,
        WorldSplitPlan {
            position_label: "world-relative surface position",
            kernel: |centered: &MeshEditBuffers, centered_request: BridgeSplitRequest| {
                let split = split_bridge_surface(centered, centered_request)?;
                Ok(SplitParts {
                    part_a: split.part_a,
                    part_b: split.part_b,
                    report: split.report,
                })
            },
            validate: |part_a: &MeshEditBuffers, part_b: &MeshEditBuffers| {
                let center = request.center.as_dvec3();
                let normal = request.normal.as_dvec3().normalize();
                let positive_min = projected_world_min(part_a, affine, center, normal);
                let negative_max = projected_world_max(part_b, affine, center, normal);
                validate_restored_gap(
                    [part_a, part_b],
                    affine,
                    normal,
                    request,
                    (positive_min, negative_max),
                )
            },
        },
    )
}

/// One split outcome before restoring local coordinates.
struct SplitParts {
    part_a: MeshEditBuffers,
    part_b: MeshEditBuffers,
    report: BridgeSplitReport,
}

/// The kernel and validation callbacks for one world-space split strategy.
struct WorldSplitPlan<K, V> {
    position_label: &'static str,
    kernel: K,
    validate: V,
}

fn bridge_split_mesh_world<K, V>(
    source: &Mesh,
    affine: DAffine3,
    request: BridgeSplitRequest,
    plan: WorldSplitPlan<K, V>,
) -> Result<CoreBridgeSplitResult, CoreBridgeSplitError>
where
    K: FnOnce(&MeshEditBuffers, BridgeSplitRequest) -> Result<SplitParts, BridgeSplitError>,
    V: FnOnce(&MeshEditBuffers, &MeshEditBuffers) -> Result<(), CoreBridgeSplitError>,
{
    let WorldSplitPlan {
        position_label,
        kernel,
        validate,
    } = plan;
    let inverse = affine.inverse();
    let matrix = affine.matrix3;
    let reflected = matrix.determinant() < 0.0;
    let center = request.center.as_dvec3();
    let mut centered = mesh_edit_buffers_from_mesh(source);

    for vertex in &mut centered.vertices {
        let local_position = DVec3::from_array(vertex.position.map(f64::from));
        let relative_world = affine.transform_point3(local_position) - center;
        vertex.position = finite_vec3(relative_world, position_label)?;
        // Normals come from the split kernel; stale importer normals are ignored.
        vertex.normal = [0.0; 3];
    }
    if reflected {
        reverse_triangle_winding(&mut centered.indices);
    }

    let centered_request = BridgeSplitRequest {
        center: Vec3::ZERO,
        normal: request.normal,
        kerf_mm: request.kerf_mm,
        disc_radius_mm: request.disc_radius_mm,
        max_disc_radius_mm: request.max_disc_radius_mm,
    };
    let split = kernel(&centered, centered_request)?;
    let mut part_a = restore_local_buffers(split.part_a, inverse, matrix, center)?;
    let mut part_b = restore_local_buffers(split.part_b, inverse, matrix, center)?;
    if reflected {
        reverse_triangle_winding(&mut part_a.indices);
        reverse_triangle_winding(&mut part_b.indices);
    }
    validate(&part_a, &part_b)?;

    let positive_name = part_name(source.name(), "Part A");
    let negative_name = part_name(source.name(), "Part B");
    Ok(CoreBridgeSplitResult {
        part_a: mesh_from_edit_buffers_named_preserving_texture(
            source,
            part_a,
            Some(positive_name),
        )?,
        part_b: mesh_from_edit_buffers_named_preserving_texture(
            source,
            part_b,
            Some(negative_name),
        )?,
        report: split.report,
    })
}

fn input_error_can_be_normalized(error: &BridgeSplitError) -> bool {
    matches!(
        error,
        BridgeSplitError::DegenerateInput { .. }
            | BridgeSplitError::DisconnectedInput { .. }
            | BridgeSplitError::OpenOrNonManifold { .. }
    )
}

fn input_preflight_request() -> BridgeSplitRequest {
    BridgeSplitRequest {
        center: Vec3::ZERO,
        normal: Vec3::X,
        kerf_mm: 0.05,
        disc_radius_mm: 1.0,
        max_disc_radius_mm: 1.0,
    }
}

fn repair_report_is_safe_for_bridge_split(report: &RepairReport) -> bool {
    report.split_nonmanifold_edges == 0
        && report.split_bowtie_vertices == 0
        && report.removed_debris_components == 0
        && report.removed_debris_triangles == 0
        && report.warnings.is_empty()
}

/// Fill rims up to `max_rim_perimeter`, in the units of `mesh`.
fn fill_small_import_rims(
    mesh: &MeshEditBuffers,
    max_rim_perimeter: f32,
) -> Result<MeshEditBuffers, CoreBridgeSplitError> {
    fill_holes(
        mesh,
        None,
        MeshEditOptions {
            max_boundary_loop: MAX_AUTOMATIC_IMPORT_RIM_EDGES,
            max_rim_perimeter_mm: Some(max_rim_perimeter),
            protect_scan_border: false,
            ..MeshEditOptions::default()
        },
    )
    .map(|result| result.mesh)
    .map_err(|error| CoreBridgeSplitError::Core(CoreError::Geometry(error.to_string())))
}

fn validate_transform(transform: Affine3A) -> Result<DAffine3, CoreBridgeSplitError> {
    let matrix = DMat3::from_cols(
        transform.matrix3.x_axis.as_dvec3(),
        transform.matrix3.y_axis.as_dvec3(),
        transform.matrix3.z_axis.as_dvec3(),
    );
    let translation = transform.translation.as_dvec3();
    if !matrix.is_finite() || !translation.is_finite() {
        return Err(invalid_transform("transform contains non-finite values"));
    }
    let max_axis = matrix
        .x_axis
        .length()
        .max(matrix.y_axis.length())
        .max(matrix.z_axis.length());
    let determinant = matrix.determinant();
    if max_axis == 0.0 || !determinant.is_finite() || determinant == 0.0 {
        return Err(invalid_transform(
            "transform is singular or numerically degenerate",
        ));
    }
    let inverse_matrix = matrix.inverse();
    let max_inverse_axis = inverse_matrix
        .x_axis
        .length()
        .max(inverse_matrix.y_axis.length())
        .max(inverse_matrix.z_axis.length());
    let condition_estimate = max_axis * max_inverse_axis;
    if !inverse_matrix.is_finite() || !condition_estimate.is_finite() || condition_estimate >= 1.0e8
    {
        return Err(invalid_transform(
            "transform is too ill-conditioned for mesh editing",
        ));
    }
    Ok(DAffine3::from_mat3_translation(matrix, translation))
}

fn validate_restored_result(
    part_a: &MeshEditBuffers,
    part_b: &MeshEditBuffers,
    transform: DAffine3,
    request: BridgeSplitRequest,
) -> Result<(), CoreBridgeSplitError> {
    validate_restored_topology(part_a, part_b)?;

    let center = request.center.as_dvec3();
    let normal = request.normal.as_dvec3().normalize();
    let positive_min = projected_world_min(part_a, transform, center, normal);
    let negative_max = projected_world_max(part_b, transform, center, normal);
    validate_restored_gap(
        [part_a, part_b],
        transform,
        normal,
        request,
        (positive_min, negative_max),
    )
}

#[cfg(feature = "robust-csg")]
pub(super) fn validate_restored_finite_result(
    part_a: &MeshEditBuffers,
    part_b: &MeshEditBuffers,
    transform: DAffine3,
    request: BridgeSplitRequest,
) -> Result<(), CoreBridgeSplitError> {
    validate_restored_topology(part_a, part_b)?;
    let center = request.center.as_dvec3();
    let normal = request.normal.as_dvec3().normalize();
    let radial_margin =
        f64::from(request.disc_radius_mm) * 1.0e-5 + f64::from(request.kerf_mm) * 0.01;
    let disc = DiscProjection {
        center,
        normal,
        radius: f64::from(request.disc_radius_mm) + radial_margin,
    };
    let positive_min = projected_world_extreme_in_disc(part_a, transform, disc, DiscExtreme::Min);
    let negative_max = projected_world_extreme_in_disc(part_b, transform, disc, DiscExtreme::Max);
    validate_restored_gap(
        [part_a, part_b],
        transform,
        normal,
        request,
        (positive_min, negative_max),
    )?;
    let tolerance = restored_gap_tolerance(
        part_a,
        part_b,
        transform.matrix3,
        normal,
        f64::from(request.kerf_mm),
    );
    robust::validate_stored_separator_clearance([part_a, part_b], transform, request, tolerance)
}

fn validate_restored_topology(
    part_a: &MeshEditBuffers,
    part_b: &MeshEditBuffers,
) -> Result<(), CoreBridgeSplitError> {
    validate_bridge_split_part(part_a).map_err(|error| {
        conversion(format!(
            "restored Part A is no longer a valid closed mesh: {error}"
        ))
    })?;
    validate_bridge_split_part(part_b).map_err(|error| {
        conversion(format!(
            "restored Part B is no longer a valid closed mesh: {error}"
        ))
    })?;
    Ok(())
}

fn validate_restored_gap(
    parts: [&MeshEditBuffers; 2],
    transform: DAffine3,
    normal: DVec3,
    request: BridgeSplitRequest,
    extents: (f64, f64),
) -> Result<(), CoreBridgeSplitError> {
    let [part_a, part_b] = parts;
    let (positive_min, negative_max) = extents;
    let observed_gap = positive_min - negative_max;
    let requested_gap = f64::from(request.kerf_mm);
    let tolerance =
        restored_gap_tolerance(part_a, part_b, transform.matrix3, normal, requested_gap);
    if !observed_gap.is_finite() || observed_gap + tolerance < requested_gap {
        return Err(conversion(
            "restoring local coordinates cannot preserve the requested separator gap".to_string(),
        ));
    }
    Ok(())
}

#[cfg(feature = "robust-csg")]
#[derive(Clone, Copy)]
struct DiscProjection {
    center: DVec3,
    normal: DVec3,
    radius: f64,
}

#[cfg(feature = "robust-csg")]
#[derive(Clone, Copy)]
enum DiscExtreme {
    Min,
    Max,
}

#[cfg(feature = "robust-csg")]
impl DiscExtreme {
    fn initial(self) -> f64 {
        match self {
            Self::Min => f64::INFINITY,
            Self::Max => f64::NEG_INFINITY,
        }
    }

    fn combine(self, left: f64, right: f64) -> f64 {
        match self {
            Self::Min => left.min(right),
            Self::Max => left.max(right),
        }
    }
}

#[cfg(feature = "robust-csg")]
fn projected_world_extreme_in_disc(
    mesh: &MeshEditBuffers,
    transform: DAffine3,
    disc: DiscProjection,
    extreme: DiscExtreme,
) -> f64 {
    let radius_sq = disc.radius * disc.radius;
    mesh.vertices
        .iter()
        .filter_map(|vertex| {
            let local = DVec3::from_array(vertex.position.map(f64::from));
            let relative = transform.transform_point3(local) - disc.center;
            let projection = relative.dot(disc.normal);
            let radial = relative - disc.normal * projection;
            (radial.length_squared() <= radius_sq).then_some(projection)
        })
        .fold(extreme.initial(), |left, right| {
            extreme.combine(left, right)
        })
}

fn restored_gap_tolerance(
    part_a: &MeshEditBuffers,
    part_b: &MeshEditBuffers,
    world_from_local: DMat3,
    normal: DVec3,
    requested_gap: f64,
) -> f64 {
    let nominal = requested_gap * MIN_RESTORED_GAP_RELATIVE_TOLERANCE;
    let cap = requested_gap * MAX_RESTORED_GAP_RELATIVE_TOLERANCE;
    // Allow for the f32 narrowing, capped, so a gap lost at huge coordinates is refused.
    nominal
        .max(restored_projection_resolution(
            part_a,
            part_b,
            world_from_local,
            normal,
        ))
        .min(cap)
}

fn restored_projection_resolution(
    part_a: &MeshEditBuffers,
    part_b: &MeshEditBuffers,
    world_from_local: DMat3,
    normal: DVec3,
) -> f64 {
    let projected_axes = [
        normal.dot(world_from_local.x_axis).abs(),
        normal.dot(world_from_local.y_axis).abs(),
        normal.dot(world_from_local.z_axis).abs(),
    ];
    let maximum_single_vertex_error = part_a
        .vertices
        .iter()
        .chain(&part_b.vertices)
        .map(|vertex| {
            vertex
                .position
                .into_iter()
                .zip(projected_axes)
                .map(|(coordinate, projected_axis)| {
                    let local_resolution =
                        f64::from(coordinate.abs().max(f32::MIN_POSITIVE) * f32::EPSILON);
                    local_resolution * projected_axis
                })
                .sum::<f64>()
        })
        .fold(0.0_f64, f64::max);
    // Each half of the separator can round towards the other.
    maximum_single_vertex_error * 2.0
}

fn projected_world_min(
    mesh: &MeshEditBuffers,
    transform: DAffine3,
    center: DVec3,
    normal: DVec3,
) -> f64 {
    mesh.vertices
        .iter()
        .map(|vertex| {
            let local = DVec3::from_array(vertex.position.map(f64::from));
            (transform.transform_point3(local) - center).dot(normal)
        })
        .fold(f64::INFINITY, f64::min)
}

fn projected_world_max(
    mesh: &MeshEditBuffers,
    transform: DAffine3,
    center: DVec3,
    normal: DVec3,
) -> f64 {
    mesh.vertices
        .iter()
        .map(|vertex| {
            let local = DVec3::from_array(vertex.position.map(f64::from));
            (transform.transform_point3(local) - center).dot(normal)
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

fn restore_local_buffers(
    mut buffers: MeshEditBuffers,
    inverse: DAffine3,
    source_matrix: DMat3,
    center: DVec3,
) -> Result<MeshEditBuffers, CoreBridgeSplitError> {
    let normal_to_local = source_matrix.transpose();
    for vertex in &mut buffers.vertices {
        let relative_world = DVec3::from_array(vertex.position.map(f64::from));
        let local_position = inverse.transform_point3(relative_world + center);
        vertex.position = finite_vec3(local_position, "restored local position")?;
        vertex.normal = transform_normal(
            DVec3::from_array(vertex.normal.map(f64::from)),
            normal_to_local,
            "restored local normal",
        )?;
    }
    Ok(buffers)
}

fn transform_normal(
    normal: DVec3,
    matrix: DMat3,
    label: &str,
) -> Result<[f32; 3], CoreBridgeSplitError> {
    if normal.length_squared() <= f64::EPSILON {
        return Ok([0.0; 3]);
    }
    let transformed = matrix * normal;
    if !transformed.is_finite() || transformed.length_squared() == 0.0 {
        return Err(conversion(format!("{label} is degenerate")));
    }
    finite_vec3(transformed.normalize(), label)
}

pub(super) fn finite_vec3(value: DVec3, label: &str) -> Result<[f32; 3], CoreBridgeSplitError> {
    if !value.is_finite() || value.abs().max_element() > f64::from(f32::MAX) {
        return Err(conversion(format!("{label} is not representable as f32")));
    }
    Ok(value.as_vec3().to_array())
}

fn reverse_triangle_winding(indices: &mut [u32]) {
    for triangle in indices.as_chunks_mut::<3>().0 {
        triangle.swap(1, 2);
    }
}

pub(super) fn part_name(source_name: Option<&str>, suffix: &str) -> String {
    source_name.map_or_else(|| suffix.to_string(), |name| format!("{name} - {suffix}"))
}

fn invalid_transform(reason: &str) -> CoreBridgeSplitError {
    CoreBridgeSplitError::InvalidTransform {
        reason: reason.to_string(),
    }
}

pub(super) fn conversion(reason: String) -> CoreBridgeSplitError {
    CoreBridgeSplitError::Conversion { reason }
}

#[cfg(test)]
mod tests;
