//! Hole filling for triangle meshes: walk the boundary rims, admit the ones that pass
//! the gates, cap them, and report what was skipped.
//!
//! Vocabulary: a rim is one closed chain of boundary edges; a cap is the triangles that
//! close it; a mark is a face selection. A mark holds a rim when at least half the rim
//! edges are marked and every owning face is at least `EDGE_RINGS` rings inside the
//! region border. The scan border is the outermost rim of a scan, left open by default.
//! A dangling triangle has three boundary edges, or two and a needle shape, and is
//! removed when `heal_boundary_rims` is set. A tooth is a face owning two consecutive rim
//! edges with surface behind it; a rag is a loose unmarked piece inside a hole. Teeth go
//! when their rim closes; rags are removed with the marked-region cleanup. `gate` admits
//! rims, `holes_cleanup` pre-cleans them, and `cap_emit` builds caps.

mod cap_emit;
mod earclip;
mod gate;
mod region;
mod report;
mod trim;
pub(crate) mod walk;

#[cfg(test)]
mod tests;

use glam::Vec3;

use super::cap_support::{build_vertex_adjacency, VertexTriangleIncidence};
use super::holes_cleanup::RimHealOutcome;
use self::walk::{build_boundary_maps, DirectedEdgeOwners};
use super::{
    copy_surviving_vertices, recompute_all_normals, remap_triangle_indices,
    validate_face_edit_buffers, validate_mesh_edit_options,
    validate_selection_against_triangle_count, EditVertex, FaceSelection, MeshEditBuffers,
    MeshEditError, MeshEditOptions, MeshEditResult,
};
use crate::attributes::surviving_vertex_indices;
use self::cap_emit::{Caps, LoopFillContext, triangulate_loop};
use self::gate::{
    border_perimeter_threshold, collect_boundary_loops, ensure_weldable_soup,
    rim_exceeds_size_cap, rim_hold, MarkedCorners, RimHold,
};
use self::region::{hole_leftovers, MarkedFaces, MarkedRegion};
use self::report::{finalize_fill_result, unchanged_fill_result};
use self::trim::{drop_triangles, mesh_without_faces, rim_box, trim_rim_teeth, TrimmedRims};

/// Edge-count floor for face-selection fills: the limit is
/// `max(MeshEditOptions::max_boundary_loop, CLOSE_HOLES_EDGE_CEILING)`. Whole-mesh
/// fills use `max_boundary_loop` alone. Also the rim-edge ceiling of the
/// hierarchical min-weight cap.
pub const CLOSE_HOLES_EDGE_CEILING: usize = 20_000;

#[derive(Copy, Clone)]
struct FillInputCounts {
    vertices: usize,
    triangles: usize,
}

/// Per-run tallies: rims closed and skipped by reason.
#[derive(Copy, Clone, Default)]
pub(crate) struct FillLoopStats {
    pub(crate) filled: usize,
    pub(crate) skipped_border: usize,
    pub(crate) skipped_oversize: usize,
    /// Rims under three edges, open chains that start at the mark, and caps refused as
    /// degenerate; reported as `MeshEditReport::skipped_damaged_rims`.
    pub(crate) skipped_degenerate: usize,
    pub(crate) skipped_partial: usize,
}

/// Close boundary loops except the scan border; a `selection` limits this to rims the
/// selection holds. The border guard applies only to whole-mesh fills with
/// `protect_scan_border` set.
///
/// # Errors
///
/// Returns [`MeshEditError`] for a point cloud, malformed triangle buffers, a
/// non-finite vertex position, an out-of-range selection or invalid options.
pub fn fill_holes(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
    options: MeshEditOptions,
) -> Result<MeshEditResult, MeshEditError> {
    fill_holes_with_outcome(mesh, selection, options).map(|(result, _)| result)
}

/// Close only holes whose rim `selection` holds; fails like [`fill_holes`].
///
/// # Errors
///
/// Returns [`MeshEditError`] under the same conditions as [`fill_holes`].
pub fn fill_selected_holes(
    mesh: &MeshEditBuffers,
    selection: &FaceSelection,
    options: MeshEditOptions,
) -> Result<MeshEditResult, MeshEditError> {
    fill_holes(mesh, Some(selection), options)
}

fn validate_fill_inputs(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
    options: MeshEditOptions,
) -> Result<(MeshEditOptions, FillInputCounts), MeshEditError> {
    let options = validate_mesh_edit_options(options)?;
    super::validate::validate_finite_positions(&mesh.vertices)?;
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    if let Some(selection) = selection {
        validate_selection_against_triangle_count(mesh.triangle_count(), selection)?;
    }
    Ok((
        options,
        FillInputCounts {
            vertices: mesh.vertices.len(),
            triangles: mesh.triangle_count(),
        },
    ))
}

/// [`fill_holes`] plus the per-loop skip breakdown; fails like [`fill_holes`].
pub(crate) fn fill_holes_with_outcome(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
    options: MeshEditOptions,
) -> Result<(MeshEditResult, FillLoopStats), MeshEditError> {
    let (options, counts) = validate_fill_inputs(mesh, selection, options)?;

    if counts.triangles == 0 || selection.is_some_and(|mask| mask.selected_count() == 0) {
        let stats = FillLoopStats::default();
        return Ok((unchanged_fill_result(mesh, counts, stats), stats));
    }

    let filled = match selection {
        Some(selection) => {
            let (region, mark) = MarkedRegion::from_selection(mesh, selection);
            let mut filled = cap_rims(&region.mesh, Some(mark), options)?;
            if filled.stats.filled == 0 && filled.healed_rims == 0 && filled.surface.kept.is_none()
            {
                let stats = filled.stats;
                return Ok((unchanged_fill_result(mesh, counts, stats), stats));
            }
            recompute_used_normals(&mut filled.surface.vertices, &filled.surface.indices)?;
            filled.surface = region.splice(mesh, filled.surface);
            filled
        }
        None => cap_rims(mesh, None, options)?,
    };
    let stats = filled.stats;
    let result = finalize_fill_result(
        mesh.topology,
        filled,
        options.compact_vertices,
        selection.is_none(),
        counts,
    )?;
    Ok((result, stats))
}

/// Recompute the normals of vertices referenced by `indices`; other vertices keep
/// theirs.
fn recompute_used_normals(
    vertices: &mut [EditVertex],
    indices: &[u32],
) -> Result<(), MeshEditError> {
    let used_indices = surviving_vertex_indices(indices, vertices.len())?;
    let (mut used, remap) = copy_surviving_vertices(vertices, &used_indices)?;
    let remapped = remap_triangle_indices(indices, &remap)?;
    recompute_all_normals(&mut used, &remapped)?;
    for (&vertex, recomputed) in used_indices.iter().zip(&used) {
        vertices[vertex].normal = recomputed.normal;
    }
    Ok(())
}

/// A mesh after capping, with a mask of the triangles it was built from.
pub(super) struct CappedSurface {
    pub(super) vertices: Vec<EditVertex>,
    pub(super) indices: Vec<u32>,
    /// One flag per triangle of the mesh this surface was built from, in that order;
    /// `false` marks triangles removed by healing or trimming. `None` when none was
    /// removed.
    pub(super) kept: Option<Vec<bool>>,
}

/// One fill run: the capped surface, the loop tallies, and the repair count.
struct FillRun {
    surface: CappedSurface,
    stats: FillLoopStats,
    /// Dangling triangles removed, boundary vertices welded and loose pieces dropped;
    /// reported as `MeshEditReport::healed_rims`.
    healed_rims: usize,
}

/// Heal the cut line of `mesh`, walk its rims and cap the qualifying ones.
fn cap_rims(
    mesh: &MeshEditBuffers,
    mut mark: Option<MarkedFaces>,
    options: MeshEditOptions,
) -> Result<FillRun, MeshEditError> {
    let triangles = mesh.triangle_count();
    // Weld first: healing a soup whose corners differ in payload would delete it.
    let welded = welded_soup(mesh, options.heal_boundary_rims)?;
    let mesh: &MeshEditBuffers = welded.as_ref().unwrap_or(mesh);
    ensure_weldable_soup(mesh)?;

    // Pre-clean so a jagged cut yields closable rims: drop dangling faces, weld boundary vertices.
    let marked = mark.as_ref().map(MarkedFaces::marked);
    let healing = if options.heal_boundary_rims {
        accept_rim_healing(
            mesh,
            super::holes_cleanup::heal_boundary_rims(mesh, marked.as_ref()),
        )
    } else {
        None
    };
    let (healed, healed_rims, kept) = match healing {
        Some(outcome) => (Some(outcome.mesh), outcome.healed, Some(outcome.keep)),
        None => (None, 0, None),
    };
    let mesh: &MeshEditBuffers = healed.as_ref().unwrap_or(mesh);
    if let (Some(mark), Some(kept)) = (mark.as_mut(), kept.as_ref()) {
        mark.retain_faces(kept);
    }
    let (mut kept, mut healed_rims) = (kept, healed_rims);

    let mut walked = walk_rims(mesh, mark.as_ref(), options)?;
    let cleaned = match mark.as_mut() {
        Some(mark) if options.heal_boundary_rims => {
            let walked_on = walked.split.as_ref().unwrap_or(mesh);
            let holes: Vec<(Vec3, Vec3)> = walked
                .admitted
                .iter()
                .map(|&rim| rim_box(walked_on, &walked.loops[rim].0))
                .collect();
            let leftovers = hole_leftovers(walked_on, mark, &holes, &walked.owner_by_edge);
            (!leftovers.faces.is_empty()).then(|| {
                drop_triangles(&mut kept, triangles, &leftovers.faces);
                healed_rims += leftovers.piece_count;
                mesh_without_faces(walked_on, mark, &leftovers.faces)
            })
        }
        _ => None,
    };
    if let Some(cleaned) = cleaned.as_ref() {
        walked = walk_rims(cleaned, mark.as_ref(), options)?;
    }
    let mesh = walked.split.as_ref().or(cleaned.as_ref()).unwrap_or(mesh);

    let mut surface = CappedSurface {
        vertices: mesh.vertices.clone(),
        indices: mesh.indices.clone(),
        kept,
    };
    let mut stats = walked.stats;
    let admitted: Vec<&[usize]> = walked
        .admitted
        .iter()
        .map(|&rim| walked.loops[rim].0.as_slice())
        .collect();
    if admitted.is_empty() {
        return Ok(FillRun {
            surface,
            stats,
            healed_rims,
        });
    }

    let trimmed = trim_rim_teeth(mesh, &admitted, &walked.owner_by_edge, mark.as_ref());
    let CappedRun {
        caps,
        teeth: tooth_faces,
        closed,
    } = cap_trimmed_rims(&trimmed, options, &mut stats)?;
    // A rim left out for lying on a loose piece in another rim's hole goes with
    // that hole's cap. When the cap is refused, the piece and its rim stay open.
    stats.skipped_degenerate += trimmed
        .dropped
        .iter()
        .filter(|parent| parent.is_none_or(|parent| closed.binary_search(&parent).is_err()))
        .count();
    // A rim that closed lost its teeth to the cap; one left open keeps them.
    if !tooth_faces.is_empty() {
        let mut next = tooth_faces.iter().copied().peekable();
        surface.indices = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .filter(|&(index, _)| next.next_if_eq(&index).is_none())
            .flat_map(|(_, triangle)| *triangle)
            .collect();
        drop_triangles(&mut surface.kept, triangles, &tooth_faces);
    }
    surface.indices.extend(caps.indices);
    surface.vertices.extend(caps.vertices);

    Ok(FillRun {
        surface,
        stats,
        healed_rims,
    })
}

struct RimWalk {
    /// The mesh the rims were walked on when boundary junctions were split.
    split: Option<MeshEditBuffers>,
    owner_by_edge: DirectedEdgeOwners,
    /// Rim vertices and perimeter in millimeters, one per loop.
    loops: Vec<(Vec<usize>, f64)>,
    /// Slots into `loops` that passed the hold and size gates.
    admitted: Vec<usize>,
    stats: FillLoopStats,
}

/// Walk the rims of `mesh`; with `mark` the mark decides, otherwise the scan border does.
fn walk_rims(
    mesh: &MeshEditBuffers,
    mark: Option<&MarkedFaces>,
    options: MeshEditOptions,
) -> Result<RimWalk, MeshEditError> {
    // Shared junctions dead-end the walk, so duplicate each per incident fan.
    let at_edge = mark.map(|mark| mark.edge_corners(mesh));
    let split = super::pinch::split_boundary_pinch_vertices(mesh, at_edge.as_deref())?
        .map(|(split, _)| split);
    let mesh = split.as_ref().unwrap_or(mesh);

    let (next_boundary_vertex, owner_by_edge, boundary_starts) = build_boundary_maps(mesh)?;
    let mut stats = FillLoopStats::default();

    let marked_vertices = mark.map(|mark| MarkedCorners {
        marked_corners: mark.marked_corners(mesh),
        edge_corners: mark.edge_corners(mesh),
    });
    let loops = collect_boundary_loops(
        mesh,
        &next_boundary_vertex,
        &boundary_starts,
        marked_vertices.as_ref(),
        &mut stats,
    )?;

    // An explicit mark may close anything it holds.
    let border_guard = options.protect_scan_border && mark.is_none();
    let border_threshold = if border_guard {
        border_perimeter_threshold(mesh, &loops)
    } else {
        f64::INFINITY
    };

    let mut admitted: Vec<usize> = Vec::new();
    for (slot, (boundary_loop, perimeter)) in loops.iter().enumerate() {
        if let Some(mark) = mark {
            match rim_hold(boundary_loop, &owner_by_edge, mark) {
                RimHold::Held => {}
                RimHold::Partial => {
                    stats.skipped_partial += 1;
                    continue;
                }
                RimHold::Untouched => continue,
            }
        }

        if border_guard && *perimeter >= border_threshold {
            stats.skipped_border += 1;
            continue;
        }

        if rim_exceeds_size_cap(boundary_loop, *perimeter, mark.is_some(), options) {
            stats.skipped_oversize += 1;
            continue;
        }
        admitted.push(slot);
    }
    Ok(RimWalk {
        split,
        owner_by_edge,
        loops,
        admitted,
        stats,
    })
}

/// Weld a triangle soup for healing; `None` when off or nothing merged. Triangle order is kept.
fn welded_soup(
    mesh: &MeshEditBuffers,
    heal_boundary_rims: bool,
) -> Result<Option<MeshEditBuffers>, MeshEditError> {
    if heal_boundary_rims {
        super::topology::weld_soup_topology(mesh)
    } else {
        Ok(None)
    }
}

struct CappedRun {
    caps: Caps,
    teeth: Vec<usize>,
    /// Places among `trimmed.rims` of the rims that closed.
    closed: Vec<usize>,
}

/// Cap each trimmed rim; returns caps, the closed rims' teeth, and their places.
fn cap_trimmed_rims(
    trimmed: &TrimmedRims,
    options: MeshEditOptions,
    stats: &mut FillLoopStats,
) -> Result<CappedRun, MeshEditError> {
    // Adjacency and incidence are built once and shared by every rim.
    let adjacency = build_vertex_adjacency(&trimmed.mesh);
    let incidence = VertexTriangleIncidence::build(&trimmed.mesh);
    let context = LoopFillContext {
        mesh: &trimmed.mesh,
        adjacency: &adjacency,
        incidence: &incidence,
    };
    let mut caps = Caps::default();
    let mut tooth_faces: Vec<usize> = Vec::new();
    let mut closed: Vec<usize> = Vec::new();
    for (slot, rim) in trimmed.rims.iter().enumerate() {
        // Only a complete cap counts as a filled hole.
        if triangulate_loop(&context, &rim.vertices, options, &mut caps)? {
            stats.filled += 1;
            closed.push(slot);
            tooth_faces.extend(&rim.removed_faces);
        } else {
            stats.skipped_degenerate += 1;
        }
    }
    tooth_faces.sort_unstable();
    tooth_faces.dedup();
    Ok(CappedRun {
        caps,
        teeth: tooth_faces,
        closed,
    })
}

/// Take a cut-line healing unless it removed every triangle.
fn accept_rim_healing(
    mesh: &MeshEditBuffers,
    outcome: Option<RimHealOutcome>,
) -> Option<RimHealOutcome> {
    outcome.filter(|outcome| !outcome.mesh.indices.is_empty() || mesh.indices.is_empty())
}
