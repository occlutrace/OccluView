use std::collections::BTreeMap;

use glam::DVec3;

use super::clip::{ClipProvenance, LineageKey};
use super::planar_cap::{triangulate_regions, triangulate_regions_best_effort};
use super::rims::{
    build_closed_cut_loops_with_provenance, build_cut_loops_with_provenance, CutLoop,
};
#[cfg(test)]
use super::rims::{build_closed_cut_loops, build_cut_loops};
use crate::topology::canonical_position_key;
use crate::{
    copy_surviving_vertices, recompute_all_normals, remap_triangle_indices, BridgeSplitError,
    MeshEditBuffers, MeshEditError,
};

#[cfg(test)]
pub(super) fn cap_open_part(
    mesh: MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    expected_normal: DVec3,
) -> Result<(MeshEditBuffers, usize), BridgeSplitError> {
    let loops = build_cut_loops(&mesh, cut_edges)?;
    cap_open_part_from_loops(mesh, untagged_loops(loops), None, expected_normal)
}

/// Cap a closed part from its cut edges; a rim with ambiguous source lineage fails the cap.
pub(super) fn cap_open_part_with_provenance(
    mesh: MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: &ClipProvenance,
    expected_normal: DVec3,
) -> Result<(MeshEditBuffers, usize), BridgeSplitError> {
    let loops = build_cut_loops_with_provenance(&mesh, cut_edges, provenance)?;
    cap_open_part_from_loops(mesh, loops, Some(provenance), expected_normal)
}

#[cfg(test)]
pub(super) fn cap_surface_part_best_effort(
    mesh: MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    expected_normal: DVec3,
) -> Result<(MeshEditBuffers, usize), BridgeSplitError> {
    let loops = build_closed_cut_loops(&mesh, cut_edges)?;
    cap_open_part_from_loops_best_effort(mesh, untagged_loops(loops), None, expected_normal)
}

/// Recover cut rims leniently, then cap each clean region and skip refused ones.
pub(super) fn cap_surface_part_best_effort_with_provenance(
    mesh: MeshEditBuffers,
    cut_edges: &[[u32; 2]],
    provenance: &ClipProvenance,
    expected_normal: DVec3,
) -> Result<(MeshEditBuffers, usize), BridgeSplitError> {
    let loops = build_closed_cut_loops_with_provenance(&mesh, cut_edges, provenance)?;
    cap_open_part_from_loops_best_effort(mesh, loops, Some(provenance), expected_normal)
}

fn cap_open_part_from_loops(
    mut mesh: MeshEditBuffers,
    loops: Vec<CutLoop>,
    provenance: Option<&ClipProvenance>,
    expected_normal: DVec3,
) -> Result<(MeshEditBuffers, usize), BridgeSplitError> {
    if loops.iter().any(|ring| !ring.cap_eligible) {
        return Err(BridgeSplitError::DamagedCutRim {
            reason: "strict cut rim has ambiguous source lineage".to_string(),
        });
    }
    let rings = loop_vertices(&loops);
    let plan = triangulate_regions(&mesh, &rings, expected_normal)?;
    apply_cut_rim_aliases(&mut mesh, &loops, &plan.accepted_loop_indices, provenance)?;
    mesh.indices.extend(plan.indices);
    compact_unreferenced_vertices(&mut mesh)?;
    recompute_all_normals(&mut mesh.vertices, &mesh.indices)?;
    Ok((mesh, plan.accepted_loop_indices.len()))
}

/// Cap every region whose rims project and nest cleanly; a region that cannot be
/// triangulated is skipped, but an empty result, a containment error or a bounds
/// failure fails the whole part.
fn cap_open_part_from_loops_best_effort(
    mut mesh: MeshEditBuffers,
    loops: Vec<CutLoop>,
    provenance: Option<&ClipProvenance>,
    expected_normal: DVec3,
) -> Result<(MeshEditBuffers, usize), BridgeSplitError> {
    let rings = loop_vertices(&loops);
    // Bounds-only vertices are rejected geometry, not rims.
    let rejected_geometry: Vec<_> = loops
        .iter()
        .map(|ring| !ring.cap_eligible || ring.bounds_only)
        .collect();
    let plan = triangulate_regions_best_effort(
        &mesh,
        &rings,
        &rejected_geometry,
        expected_normal,
    )?;
    apply_cut_rim_aliases(&mut mesh, &loops, &plan.accepted_loop_indices, provenance)?;
    mesh.indices.extend(plan.indices);
    compact_unreferenced_vertices(&mut mesh)?;
    recompute_all_normals(&mut mesh.vertices, &mesh.indices)?;
    Ok((mesh, plan.accepted_loop_indices.len()))
}

#[cfg(test)]
fn untagged_loops(loops: Vec<Vec<usize>>) -> Vec<CutLoop> {
    loops
        .into_iter()
        .map(|vertices| CutLoop {
            lineages: vec![None; vertices.len()],
            vertices,
            cap_eligible: true,
            bounds_only: false,
        })
        .collect()
}

fn loop_vertices(loops: &[CutLoop]) -> Vec<Vec<usize>> {
    loops.iter().map(|ring| ring.vertices.clone()).collect()
}

fn apply_cut_rim_aliases(
    mesh: &mut MeshEditBuffers,
    loops: &[CutLoop],
    accepted_loop_indices: &[usize],
    provenance: Option<&ClipProvenance>,
) -> Result<(), MeshEditError> {
    // Aliasing keys on position plus source lineage, so a corner of another fan at
    // the same position keeps its own index.
    let Some(provenance) = provenance else {
        return Ok(());
    };
    if provenance.corner_lineages.len() != mesh.indices.len() {
        return Err(MeshEditError::MalformedMesh {
            reason: "triangle corner lineage count does not match clipped indices".to_string(),
        });
    }

    let mut representative_by_lineage_position =
        BTreeMap::<([u32; 3], LineageKey), u32>::new();
    for &loop_index in accepted_loop_indices {
        let ring = loops
            .get(loop_index)
            .ok_or_else(|| MeshEditError::MalformedMesh {
                reason: "accepted cap loop index is out of range".to_string(),
            })?;
        if !ring.cap_eligible || ring.bounds_only {
            continue;
        }
        if ring.vertices.len() != ring.lineages.len() {
            return Err(MeshEditError::MalformedMesh {
                reason: "cap loop lineage count does not match its vertices".to_string(),
            });
        }
        for (&vertex_index, lineage) in ring.vertices.iter().zip(&ring.lineages) {
            let Some(lineage) = lineage else {
                continue;
            };
            let vertex = mesh
                .vertices
                .get(vertex_index)
                .ok_or_else(|| MeshEditError::MalformedMesh {
                    reason: "cut rim vertex is out of range while matching lineage".to_string(),
                })?;
            let representative = u32::try_from(vertex_index).map_err(|_| {
                MeshEditError::MalformedMesh {
                    reason: "cut rim representative exceeds u32::MAX".to_string(),
                }
            })?;
            representative_by_lineage_position
                .entry((canonical_position_key(vertex.position), *lineage))
                .or_insert(representative);
        }
    }

    for (corner, index) in mesh.indices.iter_mut().enumerate() {
        let lineage = provenance.corner_lineages[corner];
        if lineage.ambiguous {
            continue;
        }
        let vertex = mesh
            .vertices
            .get(*index as usize)
            .ok_or_else(|| MeshEditError::MalformedMesh {
                reason: "cut rim alias references an out-of-range index".to_string(),
            })?;
        if let Some(&representative) = representative_by_lineage_position
            .get(&(canonical_position_key(vertex.position), lineage.key))
        {
            *index = representative;
        }
    }
    Ok(())
}

fn compact_unreferenced_vertices(mesh: &mut MeshEditBuffers) -> Result<(), MeshEditError> {
    let mut referenced = vec![false; mesh.vertices.len()];
    for &index in &mesh.indices {
        if let Some(slot) = referenced.get_mut(index as usize) {
            *slot = true;
        }
    }
    if referenced.iter().all(|is_referenced| *is_referenced) {
        return Ok(());
    }
    let survivors: Vec<usize> = referenced
        .iter()
        .enumerate()
        .filter_map(|(index, is_referenced)| is_referenced.then_some(index))
        .collect();
    let (vertices, remap) = copy_surviving_vertices(&mesh.vertices, &survivors)?;
    mesh.indices = remap_triangle_indices(&mesh.indices, &remap)?;
    mesh.vertices = vertices;
    Ok(())
}
