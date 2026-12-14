//! Fill result assembly: report counts, skip warnings, vertex compaction and normals.

use crate::adjacency::vertex_index;
use crate::{
    MeshEditBuffers, MeshEditError, MeshEditReport, MeshEditResult, MeshEditWarning, MeshTopology,
    copy_surviving_vertices, recompute_all_normals, remap_triangle_indices,
};

use super::{FillInputCounts, FillLoopStats, FillRun};

/// Result that preserves every input buffer and reports the run's counts.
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
            skipped_damaged_rims: stats.skipped_damaged,
            skipped_partial_rims: stats.skipped_partial,
            healed_rims: 0,
            warnings: skipped_loop_warnings(stats),
        },
    }
}

/// One [`MeshEditWarning::DegenerateGeometry`] per loop skipped as border, oversize or damaged.
fn skipped_loop_warnings(stats: FillLoopStats) -> Vec<MeshEditWarning> {
    vec![
        MeshEditWarning::DegenerateGeometry;
        stats.skipped_border + stats.skipped_oversize + stats.skipped_damaged
    ]
}

/// Assemble the result; normals are skipped when the filler already left them current.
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
    let warnings = skipped_loop_warnings(stats);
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
            skipped_damaged_rims: stats.skipped_damaged,
            skipped_partial_rims: stats.skipped_partial,
            healed_rims,
            warnings,
        },
    })
}

/// Indices referenced by `indices`, each listed at its first use; `MalformedMesh` on a bad index.
pub(super) fn surviving_vertex_indices(
    indices: &[u32],
    vertex_count: usize,
) -> Result<Vec<usize>, MeshEditError> {
    let mut seen = vec![false; vertex_count];
    let mut surviving = Vec::new();
    for (position, &raw_index) in indices.iter().enumerate() {
        let index = vertex_index(raw_index, position)?;
        let seen = seen.get_mut(index).ok_or_else(|| MeshEditError::MalformedMesh {
            reason: format!(
                "index {raw_index} at position {position} is out of range for vertex_count \
                 {vertex_count}"
            ),
        })?;
        if !*seen {
            *seen = true;
            surviving.push(index);
        }
    }
    Ok(surviving)
}

#[cfg(test)]
mod tests {
    use super::surviving_vertex_indices;
    use crate::MeshEditError;

    #[test]
    fn surviving_vertex_indices_rejects_an_index_past_vertex_count() {
        assert!(matches!(
            surviving_vertex_indices(&[0, 1], 1),
            Err(MeshEditError::MalformedMesh { .. })
        ));
    }

    #[test]
    fn surviving_vertex_indices_lists_each_used_vertex_once_in_first_use_order() {
        let indices = [2_u32, 0, 2, 1, 0];
        assert_eq!(
            surviving_vertex_indices(&indices, 3).expect("valid indices"),
            vec![2, 0, 1]
        );
    }
}
