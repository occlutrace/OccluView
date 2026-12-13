use glam::DVec3;

use super::cap::{
    cap_open_part_with_provenance, cap_surface_part_best_effort_with_provenance,
};
use super::clip::{clip_bridge_open, clip_bridge_surface_open};
use super::validate::{
    validate_separation, validate_output, validate_vertex_attributes,
    validate_vertex_positions_and_uvs,
};
use super::{BridgeSplitRequest, BridgeSplitResult, SurfaceSplitResult};
use crate::{recompute_all_normals, BridgeSplitError, MeshEditBuffers};

/// Split one closed bridge mesh with a finite separator disc and return two
/// independently closed, manufacturable parts. The operation is all-or-nothing:
/// no partial result escapes on any failure.
///
/// # Errors
/// Returns a typed [`BridgeSplitError`] when the source, disc placement, cut
/// loops, caps, final topology, or requested separation is invalid.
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

/// Clip an open or multi-component dental surface with the same disc checks as
/// [`split_bridge`]. Closed-topology validation is not applied; natural borders
/// are preserved and only simple, closed cut rims are capped, so `parts_closed`
/// stays false.
///
/// # Errors
/// Returns a typed [`BridgeSplitError`] for malformed buffers, invalid disc
/// settings, a miss, or a cut that cannot produce two non-empty surface pieces.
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

/// Clone the mesh and rebuild every normal from triangle winding, leaving the
/// caller's buffers untouched. Positions, indices and UVs are validated
/// inputs; corrupt importer normals never reach clipping or interpolation.
fn clone_with_rebuilt_normals(
    mesh: &MeshEditBuffers,
) -> Result<MeshEditBuffers, BridgeSplitError> {
    validate_vertex_positions_and_uvs(mesh)?;
    let mut prepared = mesh.clone();
    recompute_all_normals(&mut prepared.vertices, &prepared.indices)?;
    validate_vertex_attributes(&prepared)?;
    Ok(prepared)
}

fn cap_surface_rims_best_effort(
    mesh: MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: &super::clip::ClipProvenance,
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
            // Open or branching cut paths stay uncapped: filling across anatomy
            // is worse than returning the cut surface.
            Err(_) => (mesh, 0),
        },
    }
}

#[allow(clippy::cast_possible_truncation)]
pub(super) fn finite_f64_to_f32(value: f64) -> f32 {
    debug_assert!(value.is_finite());
    value as f32
}
