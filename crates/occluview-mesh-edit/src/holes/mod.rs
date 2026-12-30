//! Hole filling: walk boundary rims, cap the admitted ones, and report skips.

mod cap_emit;
pub(crate) mod cleanup;
pub(crate) mod earclip;
pub(crate) mod gate;
pub(crate) mod region;
mod report;
mod trim;
pub(crate) mod walk;

use glam::Vec3;

use self::cap_emit::{Caps, LoopFillContext, triangulate_loop};
use self::cleanup::RimHealOutcome;
use self::gate::{
    LoopWalk, MarkedCorners, RimHold, border_perimeter_threshold, collect_boundary_loops,
    ensure_weldable_soup, rim_exceeds_size_cap, rim_hold,
};
use self::region::{MarkedFaces, MarkedRegion, hole_leftovers};
use self::report::{finalize_fill_result, surviving_vertex_indices, unchanged_fill_result};
use self::trim::{TrimmedRims, drop_triangles, mesh_without_faces, rim_box, trim_rim_teeth};
use self::walk::{DirectedEdgeOwners, build_boundary_maps};
use super::{
    EditVertex, FaceSelection, MeshEditBuffers, MeshEditError, MeshEditOptions, MeshEditResult,
    copy_surviving_vertices, recompute_all_normals, remap_triangle_indices,
    validate_face_edit_buffers, validate_mesh_edit_options,
    validate_selection_against_triangle_count,
};
use crate::cap::support::{VertexTriangleIncidence, build_vertex_adjacency};
use crate::topology::seams::Surface;
use crate::topology::{TopologyWeldPolicy, canonical_topology};

/// Edge-limit floor for selection fills and largest rim the hierarchical min-weight cap accepts.
pub const CLOSE_HOLES_EDGE_CEILING: usize = 20_000;

#[derive(Copy, Clone)]
struct FillInputCounts {
    vertices: usize,
    triangles: usize,
}

#[derive(Copy, Clone, Default)]
pub(crate) struct FillLoopStats {
    pub(crate) filled: usize,
    pub(crate) skipped_border: usize,
    pub(crate) skipped_oversize: usize,
    pub(crate) skipped_damaged: usize,
    pub(crate) skipped_partial: usize,
}

/// A fill result with its loop counts.
pub(crate) struct FillOutcome {
    pub(crate) result: MeshEditResult,
    pub(crate) stats: FillLoopStats,
    /// One flag per source triangle, `None` when all survive; caps follow the survivors.
    pub(crate) kept: Option<Vec<bool>>,
}

/// Close boundary loops; with `selection`, only rims the selection holds close and
/// the scan-border guard is off.
///
/// # Errors
/// Returns [`MeshEditError`] for a point cloud, malformed buffers, a bad selection
/// or invalid options.
pub fn fill_holes(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
    options: MeshEditOptions,
) -> Result<MeshEditResult, MeshEditError> {
    fill_holes_with_outcome(mesh, selection, options).map(|outcome| outcome.result)
}

/// Close only holes whose rim `selection` holds.
///
/// # Errors
/// Same conditions as [`fill_holes`].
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
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    crate::model::validate::validate_finite_positions(&mesh.vertices)?;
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

pub(crate) fn fill_holes_with_outcome(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
    options: MeshEditOptions,
) -> Result<FillOutcome, MeshEditError> {
    let (options, counts) = validate_fill_inputs(mesh, selection, options)?;

    if counts.triangles == 0 || selection.is_some_and(|mask| mask.selected_count() == 0) {
        return Ok(unchanged_fill(mesh, counts, FillLoopStats::default()));
    }

    let filled = match selection {
        Some(selection) => {
            let (region, mark) = MarkedRegion::from_selection(mesh, selection);
            let mut filled = cap_textured_rims(&region.mesh, Some(mark), options)?;
            if filled.stats.filled == 0 && filled.healed_rims == 0 && filled.surface.kept.is_none()
            {
                return Ok(unchanged_fill(mesh, counts, filled.stats));
            }
            recompute_used_normals(&mut filled.surface.vertices, &filled.surface.indices)?;
            filled.surface = region.splice(mesh, filled.surface);
            filled
        }
        None => cap_textured_rims(mesh, None, options)?,
    };
    let stats = filled.stats;
    let kept = filled.surface.kept.clone();
    let result = finalize_fill_result(
        mesh.topology,
        filled,
        options.compact_vertices,
        selection.is_none(),
        counts,
    )?;
    Ok(FillOutcome {
        result,
        stats,
        kept,
    })
}

fn unchanged_fill(
    mesh: &MeshEditBuffers,
    counts: FillInputCounts,
    stats: FillLoopStats,
) -> FillOutcome {
    FillOutcome {
        result: unchanged_fill_result(mesh, counts, stats),
        stats,
        kept: None,
    }
}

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

pub(super) struct CappedSurface {
    pub(super) vertices: Vec<EditVertex>,
    pub(super) indices: Vec<u32>,
    /// One flag per source triangle; `false` marks a removed triangle.
    pub(super) kept: Option<Vec<bool>>,
}

struct FillRun {
    surface: CappedSurface,
    stats: FillLoopStats,
    healed_rims: usize,
}

struct PreparedRims {
    welded: Option<MeshEditBuffers>,
    healed: Option<MeshEditBuffers>,
    healed_rims: usize,
    kept: Option<Vec<bool>>,
}

fn prepare_rim_mesh(
    mesh: &MeshEditBuffers,
    mark: &mut Option<MarkedFaces>,
    options: MeshEditOptions,
) -> Result<PreparedRims, MeshEditError> {
    // Weld first: healing a soup whose corners differ in payload would delete it.
    let welded = welded_soup(mesh, options.heal_boundary_rims)?;
    let mesh: &MeshEditBuffers = welded.as_ref().unwrap_or(mesh);
    ensure_weldable_soup(mesh)?;

    let marked = mark.as_ref().map(MarkedFaces::marked);
    let healing = if options.heal_boundary_rims {
        accept_rim_healing(mesh, cleanup::heal_boundary_rims(mesh, marked.as_ref()))
    } else {
        None
    };
    let (healed, healed_rims, kept) = match healing {
        Some(outcome) => (Some(outcome.mesh), outcome.healed, Some(outcome.keep)),
        None => (None, 0, None),
    };
    if let (Some(mark), Some(kept)) = (mark.as_mut(), kept.as_ref()) {
        mark.retain_faces(kept);
    }
    Ok(PreparedRims {
        welded,
        healed,
        healed_rims,
        kept,
    })
}

/// The surface of a mesh with texture seams, `None` without them. Repair welds and carries the
/// seams itself and turns rim healing off.
fn seam_surface(
    mesh: &MeshEditBuffers,
    options: MeshEditOptions,
) -> Result<Option<Surface>, MeshEditError> {
    let uv = |index: u32| {
        mesh.vertices
            .get(index as usize)
            .map(|vertex| vertex.uv.map(f32::to_bits))
    };
    if !options.heal_boundary_rims {
        return Ok(None);
    }
    let points = canonical_topology(mesh, TopologyWeldPolicy::FullPayload)?;
    let has_seams = mesh
        .indices
        .iter()
        .zip(points.indices())
        .any(|(&corner, &point)| corner != point && uv(corner) != uv(point));
    Ok(has_seams.then(|| Surface::new(mesh.clone(), points.indices().to_vec())))
}

/// [`cap_rims`] that keeps the UV of every scan corner: the rims are found on the surface
/// joined across the texture seams, and the seams are put back afterwards.
fn cap_textured_rims(
    mesh: &MeshEditBuffers,
    mark: Option<MarkedFaces>,
    options: MeshEditOptions,
) -> Result<FillRun, MeshEditError> {
    let Some(mut seams) = seam_surface(mesh, options)? else {
        return cap_rims(mesh, mark, options, None);
    };
    let mut run = cap_rims(&seams.mesh, mark, options, Some(&seams))?;
    let capped = MeshEditBuffers {
        vertices: run.surface.vertices,
        indices: run.surface.indices,
        topology: mesh.topology,
    };
    seams.accept_fill(capped, run.surface.kept.as_deref());
    let textured = seams.into_textured_mesh()?;
    run.surface.vertices = textured.vertices;
    run.surface.indices = textured.indices;
    Ok(run)
}

fn cap_rims(
    mesh: &MeshEditBuffers,
    mut mark: Option<MarkedFaces>,
    options: MeshEditOptions,
    seams: Option<&Surface>,
) -> Result<FillRun, MeshEditError> {
    let triangles = mesh.triangle_count();
    let PreparedRims {
        welded,
        healed,
        healed_rims,
        kept,
    } = prepare_rim_mesh(mesh, &mut mark, options)?;
    let mesh: &MeshEditBuffers = healed.as_ref().or(welded.as_ref()).unwrap_or(mesh);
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
            let leftovers = hole_leftovers(walked_on, mark, &holes);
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

    let mut trimmed = trim_rim_teeth(mesh, &admitted, &walked.owner_by_edge, mark.as_ref());
    if let Some(seams) = seams {
        carry_seam_uvs(seams, &mut trimmed, surface.kept.clone(), triangles);
    }
    let CappedRun {
        caps,
        closed_removed_faces,
        closed_rims,
    } = cap_trimmed_rims(&trimmed, options, &mut stats)?;
    stats.skipped_damaged += trimmed
        .dropped_parents
        .iter()
        .filter(|parent| parent.is_none_or(|parent| closed_rims.binary_search(&parent).is_err()))
        .count();
    if !closed_removed_faces.is_empty() {
        surface.indices = indices_without(mesh, &closed_removed_faces);
        drop_triangles(&mut surface.kept, triangles, &closed_removed_faces);
    }
    surface.indices.extend(caps.indices);
    surface.vertices.extend(caps.vertices);

    Ok(FillRun {
        surface,
        stats,
        healed_rims,
    })
}

/// Takes the texture coordinates of the faces that survive trimming onto the trimmed rims.
fn carry_seam_uvs(
    seams: &Surface,
    trimmed: &mut TrimmedRims,
    mut kept: Option<Vec<bool>>,
    triangles: usize,
) {
    let mut gone: Vec<usize> = trimmed
        .rims
        .iter()
        .flat_map(|rim| rim.removed_faces.iter().copied())
        .collect();
    gone.sort_unstable();
    gone.dedup();
    drop_triangles(&mut kept, triangles, &gone);
    seams.carry_rim_uvs_into(&mut trimmed.mesh, kept.as_deref());
}

/// The mesh indices without the listed faces, which must be sorted.
fn indices_without(mesh: &MeshEditBuffers, faces: &[usize]) -> Vec<u32> {
    let mut next = faces.iter().copied().peekable();
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|&(index, _)| next.next_if_eq(&index).is_none())
        .flat_map(|(_, triangle)| *triangle)
        .collect()
}

struct RimWalk {
    split: Option<MeshEditBuffers>,
    owner_by_edge: DirectedEdgeOwners,
    loops: Vec<(Vec<usize>, f64)>,
    admitted: Vec<usize>,
    stats: FillLoopStats,
}

fn walk_rims(
    mesh: &MeshEditBuffers,
    mark: Option<&MarkedFaces>,
    options: MeshEditOptions,
) -> Result<RimWalk, MeshEditError> {
    let at_edge = mark.map(|mark| mark.edge_corners(mesh));
    let split = crate::topology::pinch::split_boundary_pinch_vertices(mesh, at_edge.as_deref())?
        .map(|(split, _)| split);
    let mesh = split.as_ref().unwrap_or(mesh);

    let (next_boundary_vertex, owner_by_edge, boundary_starts) = build_boundary_maps(mesh)?;
    let mut stats = FillLoopStats::default();

    let marked_vertices = mark.map(|mark| MarkedCorners {
        marked: mark.marked_corners(mesh),
        edge: mark.edge_corners(mesh),
    });
    let loops = collect_boundary_loops(
        mesh,
        &LoopWalk {
            next_boundary_vertex: &next_boundary_vertex,
            boundary_starts: &boundary_starts,
            marked: marked_vertices.as_ref(),
            units_to_mm: options.units_to_mm,
        },
        &mut stats,
    )?;

    let border_guard = options.protect_scan_border && mark.is_none();
    let border_threshold = if border_guard {
        border_perimeter_threshold(mesh, &loops, options.units_to_mm)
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
    closed_removed_faces: Vec<usize>,
    closed_rims: Vec<usize>,
}

fn cap_trimmed_rims(
    trimmed: &TrimmedRims,
    options: MeshEditOptions,
    stats: &mut FillLoopStats,
) -> Result<CappedRun, MeshEditError> {
    let adjacency = build_vertex_adjacency(&trimmed.mesh);
    let incidence = VertexTriangleIncidence::build(&trimmed.mesh);
    let context = LoopFillContext {
        mesh: &trimmed.mesh,
        adjacency: &adjacency,
        incidence: &incidence,
    };
    let mut caps = Caps::default();
    let mut closed_removed_faces: Vec<usize> = Vec::new();
    let mut closed_rims: Vec<usize> = Vec::new();
    for (slot, rim) in trimmed.rims.iter().enumerate() {
        if triangulate_loop(&context, &rim.vertices, options, &mut caps)? {
            stats.filled += 1;
            closed_rims.push(slot);
            closed_removed_faces.extend(&rim.removed_faces);
        } else {
            stats.skipped_damaged += 1;
        }
    }
    closed_removed_faces.sort_unstable();
    closed_removed_faces.dedup();
    Ok(CappedRun {
        caps,
        closed_removed_faces,
        closed_rims,
    })
}

fn accept_rim_healing(
    mesh: &MeshEditBuffers,
    outcome: Option<RimHealOutcome>,
) -> Option<RimHealOutcome> {
    outcome.filter(|outcome| !outcome.mesh.indices.is_empty() || mesh.indices.is_empty())
}

#[cfg(test)]
mod tests;
