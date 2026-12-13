use crate::adjacency::vertex_index;
use super::{FillInputCounts, FillLoopStats, FillRun};
use crate::{
    MeshEditBuffers, MeshEditError, MeshEditReport, MeshEditResult, MeshEditWarning, MeshTopology,
    copy_surviving_vertices, recompute_all_normals, remap_triangle_indices,
};

/// Result when no hole was closed and nothing was healed: every input buffer
/// preserved, with what the run counted.
pub(super) fn unchanged_fill_result(
    mesh: &MeshEditBuffers,
    counts: FillInputCounts,
    stats: FillLoopStats,
) -> MeshEditResult {
    MeshEditResult {
        mesh: mesh.clone(),
        report: MeshEditReport {
            input_vertices: counts.vertices,
            input_triangles: counts.triangles,
            output_vertices: counts.vertices,
            output_triangles: counts.triangles,
            removed_triangles: 0,
            filled_holes: 0,
            skipped_border_rims: stats.skipped_border,
            skipped_oversize_rims: stats.skipped_oversize,
            skipped_damaged_rims: stats.skipped_degenerate,
            skipped_partial_rims: stats.skipped_partial,
            healed_rims: 0,
            warnings: skip_warnings(stats),
        },
    }
}

/// Public contract: one [`MeshEditWarning::DegenerateGeometry`] per loop
/// skipped as border, oversize or damaged. The report's `skipped_*` counters
/// carry the per-reason breakdown.
fn skip_warnings(stats: FillLoopStats) -> Vec<MeshEditWarning> {
    vec![
        MeshEditWarning::DegenerateGeometry;
        stats.skipped_border + stats.skipped_oversize + stats.skipped_degenerate
    ]
}

/// Assemble the result. `recompute_normals` is off when the filler already
/// left current normals on everything it changed.
pub(super) fn finalize_fill_result(
    topology: MeshTopology,
    filled: FillRun,
    compact_vertices: bool,
    recompute_normals: bool,
    counts: FillInputCounts,
) -> Result<MeshEditResult, MeshEditError> {
    let FillRun {
        surface,
        stats,
        healed_rims,
    } = filled;
    let warnings = skip_warnings(stats);
    let removed_triangles = surface
        .kept
        .as_ref()
        .map_or(0, |kept| kept.iter().filter(|&&kept| !kept).count());
    let (mut vertices, indices) = if compact_vertices {
        let surviving_vertex_indices =
            surviving_vertex_indices(&surface.indices, surface.vertices.len())?;
        let (copied_vertices, remap) =
            copy_surviving_vertices(&surface.vertices, &surviving_vertex_indices)?;
        let remapped_indices = remap_triangle_indices(&surface.indices, &remap)?;
        (copied_vertices, remapped_indices)
    } else {
        (surface.vertices, surface.indices)
    };

    if recompute_normals {
        recompute_all_normals(&mut vertices, &indices)?;
    }
    let output_vertices = vertices.len();
    let output_triangles = indices.len() / 3;

    Ok(MeshEditResult {
        mesh: MeshEditBuffers {
            vertices,
            indices,
            topology,
        },
        report: MeshEditReport {
            input_vertices: counts.vertices,
            input_triangles: counts.triangles,
            output_vertices,
            output_triangles,
            removed_triangles,
            filled_holes: stats.filled,
            skipped_border_rims: stats.skipped_border,
            skipped_oversize_rims: stats.skipped_oversize,
            skipped_damaged_rims: stats.skipped_degenerate,
            skipped_partial_rims: stats.skipped_partial,
            healed_rims,
            warnings,
        },
    })
}

/// The vertices the triangles use, in the order they first use them.
pub(super) fn surviving_vertex_indices(
    indices: &[u32],
    vertex_count: usize,
) -> Result<Vec<usize>, MeshEditError> {
    let mut seen = vec![false; vertex_count];
    let mut surviving = Vec::new();
    for (triangle_index, &raw_index) in indices.iter().enumerate() {
        let index = vertex_index(raw_index, triangle_index)?;
        // An index past the vertices is reported by the copy that follows.
        if seen.get(index).is_none_or(|seen| !*seen) {
            if let Some(seen) = seen.get_mut(index) {
                *seen = true;
            }
            surviving.push(index);
        }
    }
    Ok(surviving)
}
