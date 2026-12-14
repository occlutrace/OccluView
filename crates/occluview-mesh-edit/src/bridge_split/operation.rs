use glam::DVec3;

use super::cap::{
    cap_open_part_with_provenance, cap_surface_part_best_effort_with_provenance,
};
use super::clip::{clip_bridge_open, clip_bridge_surface_open};
use super::lineage::ClipProvenance;
use super::validate::{
    validate_separation, validate_output, validate_vertex_attributes,
    validate_vertex_positions_and_uvs,
};
use super::{BridgeSplitRequest, BridgeSplitResult, SurfaceSplitResult};
use crate::{recompute_all_normals, BridgeSplitError, MeshEditBuffers};

/// Split one closed, oriented manifold bridge mesh into two closed parts at the planes
/// `±kerf_mm / 2` along the normalized `request.normal` through `request.center`.
/// Part A is the positive side and part B the negative side. Input normals are ignored
/// and rebuilt from the clipped geometry; positions and UVs must be finite.
/// # Errors
/// Returns [`BridgeSplitError`] for malformed buffers, empty, degenerate, disconnected or
/// non-manifold input, an invalid request, a disc that is too small or above the limit, a
/// missed or tangent cut, a damaged or ambiguous cut rim, a failed cap, invalid capped output,
/// or parts closer than `kerf_mm`.
pub fn split_bridge(
    mesh: &MeshEditBuffers,
    request: BridgeSplitRequest,
) -> Result<BridgeSplitResult, BridgeSplitError> {
    let prepared = clone_with_rebuilt_normals(mesh)?;
    let open = clip_bridge_open(&prepared, request)?;
    let normal = request.normal.as_dvec3().normalize();
    let (positive_mesh, positive_loop_count) =
        cap_open_part_with_provenance(
            open.part_a,
            &open.part_a_cut_edges,
            &open.part_a_provenance,
            -normal,
        )?;
    let (negative_mesh, negative_loop_count) =
        cap_open_part_with_provenance(
            open.part_b,
            &open.part_b_cut_edges,
            &open.part_b_provenance,
            normal,
        )?;

    validate_output("Part A", &positive_mesh)?;
    validate_output("Part B", &negative_mesh)?;
    validate_separation(&positive_mesh, &negative_mesh, request)?;

    let mut report = open.report;
    report.part_a_triangles = positive_mesh.triangle_count();
    report.part_b_triangles = negative_mesh.triangle_count();
    report.part_a_cut_loops = positive_loop_count;
    report.part_b_cut_loops = negative_loop_count;
    report.parts_closed = true;
    Ok(BridgeSplitResult {
        part_a: positive_mesh,
        part_b: negative_mesh,
        report,
    })
}

/// Clip one triangle mesh surface and cap only simple closed cut rims; a refused rim stays
/// open, so the parts may remain open and `report.parts_closed` is false. Input normals are
/// ignored and rebuilt from the clipped geometry; positions and UVs must be finite.
/// # Errors
/// Returns [`BridgeSplitError`] for malformed buffers, invalid request, a disc too small or above
/// the limit, a missed or tangent cut, non-finite attributes, or parts closer than `kerf_mm`.
pub fn split_bridge_surface(
    mesh: &MeshEditBuffers,
    request: BridgeSplitRequest,
) -> Result<SurfaceSplitResult, BridgeSplitError> {
    let prepared = clone_with_rebuilt_normals(mesh)?;
    let open = clip_bridge_surface_open(&prepared, request)?;
    let normal = request.normal.as_dvec3().normalize();
    let (part_a, a_cut_loops) = cap_surface_rims_best_effort(
        open.part_a,
        &open.part_a_cut_edges,
        &open.part_a_provenance,
        -normal,
    );
    let (part_b, b_cut_loops) = cap_surface_rims_best_effort(
        open.part_b,
        &open.part_b_cut_edges,
        &open.part_b_provenance,
        normal,
    );
    validate_vertex_attributes(&part_a)?;
    validate_vertex_attributes(&part_b)?;
    validate_separation(&part_a, &part_b, request)?;

    let mut report = open.report;
    report.part_a_triangles = part_a.triangle_count();
    report.part_b_triangles = part_b.triangle_count();
    report.part_a_cut_loops = a_cut_loops;
    report.part_b_cut_loops = b_cut_loops;
    report.parts_closed = false;
    Ok(SurfaceSplitResult {
        part_a,
        part_b,
        report,
    })
}

fn clone_with_rebuilt_normals(
    mesh: &MeshEditBuffers,
) -> Result<MeshEditBuffers, BridgeSplitError> {
    validate_vertex_positions_and_uvs(mesh)?;
    let mut prepared = mesh.clone();
    recompute_all_normals(&mut prepared.vertices, &prepared.indices)?;
    validate_vertex_attributes(&prepared)?;
    Ok(prepared)
}

/// Cap a surface part, falling back to the strict rim walker and then to the uncapped part;
/// returns the part and the number of capped rims.
fn cap_surface_rims_best_effort(
    mesh: MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: &ClipProvenance,
    expected_normal: DVec3,
) -> (MeshEditBuffers, usize) {
    match cap_surface_part_best_effort_with_provenance(
        mesh.clone(),
        cut_edges,
        provenance,
        expected_normal,
    ) {
        Ok((capped, loops)) => (capped, loops),
        Err(_) => match cap_open_part_with_provenance(
            mesh.clone(),
            cut_edges,
            provenance,
            expected_normal,
        ) {
            Ok((capped, loops)) => (capped, loops),
            // Open or branching cut paths stay uncapped and report zero capped loops.
            Err(_) => (mesh, 0),
        },
    }
}
