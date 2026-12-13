mod cap_emit;
mod holes_report;
mod holes_trim;

use super::cap_guard::VertexTriangleIncidence;
use super::cap_support::build_vertex_adjacency;
use super::holes_cleanup::RimHealOutcome;
use super::holes_gate::{
    border_perimeter_threshold, collect_boundary_loops, ensure_weldable_soup,
    rim_exceeds_size_cap, rim_hold, MarkedCorners, RimHold,
};
use super::holes_region::{hole_leftovers, MarkedFaces, MarkedRegion};
use super::holes_walk::{build_boundary_maps, DirectedEdgeOwners};
use super::{
    copy_surviving_vertices, recompute_all_normals, remap_triangle_indices,
    validate_face_edit_buffers, validate_mesh_edit_options,
    validate_selection_against_triangle_count, EditVertex, FaceSelection, MeshEditBuffers,
    MeshEditError, MeshEditOptions, MeshEditResult,
};
use self::cap_emit::{Caps, LoopFillContext, triangulate_loop};
use self::holes_report::{finalize_fill_result, surviving_vertex_indices, unchanged_fill_result};
use self::holes_trim::{drop_triangles, mesh_without_faces, rim_box, trim_rim_teeth, TrimmedRims};
use glam::Vec3;

/// Edge-count floor for closing holes held by a face selection: the selection
/// gate takes `max(options.max_boundary_loop, this)`; whole-mesh fills use the
/// option alone. Bounded well under the ear-clip's `u16` rim limit and within
/// its measured cost, so a huge accidental selection cannot hang the tool.
/// Exported so every caller reads one number: a caller-side copy larger than
/// this would override changes to it.
pub const CLOSE_HOLES_EDGE_CEILING: usize = 20_000;

#[derive(Copy, Clone)]
struct FillInputCounts {
    vertices: usize,
    triangles: usize,
}

/// Per-run tallies: rims closed and skipped by reason (scan border, size
/// restraint, damage). Skipped border, oversize and damaged loops each add one
/// warning. Partial rims carry a counter only. The repair pipeline disables the
/// border guard, so `skipped_border` is zero there, and it maps oversize skips to
/// informational `open_rims_left`.
#[derive(Copy, Clone, Default)]
pub(crate) struct FillLoopStats {
    /// Boundary loops closed with a complete cap.
    pub(crate) filled: usize,
    /// Rims protected as the scan's natural outer boundary.
    pub(crate) skipped_border: usize,
    /// Rims skipped only because they exceed the effective size cap.
    pub(crate) skipped_oversize: usize,
    /// Rims skipped as non-simple, too short, degenerate, or with a cap that
    /// would pierce nearby surface.
    pub(crate) skipped_degenerate: usize,
    /// Rims a mark touches but does not hold.
    pub(crate) skipped_partial: usize,
}

/// Close boundary loops: every interior hole except the scan's natural outer boundary,
/// which border protection leaves open. Border protection (`protect_scan_border`,
/// whole-mesh path only) calls a rim border when its perimeter reaches half the largest
/// rim's and half the referenced bbox diagonal, or, for a lone rim, the full diagonal.
/// Other rims close unless over `max_boundary_loop` or `max_rim_perimeter_mm`; skipped
/// border, oversize and damaged loops each add a `MeshEditWarning`.
///
/// A `selection` narrows this to rims the mark holds: at least half the rim's edges owned
/// by marked faces, every owner inside the mark's box. Partial rims count in
/// `skipped_partial_rims` and the rest comes back unchanged; the edge cap is at least
/// `CLOSE_HOLES_EDGE_CEILING`, the border guard is off and the mm restraint stays on.
///
/// Tiny rims get the plain planar ear cap, larger ones a shaped cap on a planar or
/// projection-free base, the planar base skipped past `MAX_PLANAR_LOOP`. A cap is never
/// partial or colliding with the surface, and rims meeting at one vertex are split first.
/// Teeth, rags and flakes in a closing hole go with the cap, and rag pieces count in
/// `healed_rims`.
///
/// # Errors
/// Typed validation errors for unsupported point clouds, malformed triangles, invalid
/// selections, invalid options or invalid rebuilt indices.
pub fn fill_holes(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
    options: MeshEditOptions,
) -> Result<MeshEditResult, MeshEditError> {
    fill_holes_with_outcome(mesh, selection, options).map(|(result, _)| result)
}

/// Close only holes whose rim an explicit face selection holds. This is the
/// user-facing Mesh Editor contract; an empty selection is a valid no-op and
/// never widens into a whole-mesh repair.
///
/// # Errors
/// Returns the same typed validation or cap errors as [`fill_holes`].
pub fn fill_selected_holes(
    mesh: &MeshEditBuffers,
    selection: &FaceSelection,
    options: MeshEditOptions,
) -> Result<MeshEditResult, MeshEditError> {
    fill_holes(mesh, Some(selection), options)
}

/// Validate the fill inputs and take the counts the report is measured against.
fn validate_fill_inputs(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
    options: MeshEditOptions,
) -> Result<(MeshEditOptions, FillInputCounts), MeshEditError> {
    let options = validate_mesh_edit_options(options)?;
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

/// [`fill_holes`] plus the per-loop skip breakdown the repair pipeline needs.
///
/// The returned [`MeshEditResult`] is exactly what [`fill_holes`] returns
/// (same mesh, same report, same warnings); the stats only add resolution.
///
/// # Errors
/// Returns the same typed validation or cap errors as [`fill_holes`].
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

    // A mark is local, so the filler works on the faces in the mark's box and
    // the result goes back into the scan. Without a mark the whole mesh is the
    // subject.
    let filled = match selection {
        Some(selection) => {
            let (region, mark) = MarkedRegion::from_selection(mesh, selection);
            let mut filled = cap_rims(&region.mesh, Some(mark), options)?;
            // A mark that closed nothing and healed nothing leaves the scan as
            // it came, and the report says what kept its rims open.
            if filled.stats.filled == 0 && filled.healed_rims == 0 && filled.surface.kept.is_none()
            {
                let stats = filled.stats;
                return Ok((unchanged_fill_result(mesh, counts, stats), stats));
            }
            // The region changed, so its normals are recomputed, on the region
            // alone; the rest of the scan keeps the normals it came with.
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

/// Recompute the normals of the vertices a surface's triangles use; a vertex
/// no triangle uses keeps the normal it has, and does not vote on the normals
/// of the vertices that share its position.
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

/// What the filler made of a surface: its vertices followed by the ones the
/// filler added, the triangles that survived followed by the caps.
pub(super) struct CappedSurface {
    pub(super) vertices: Vec<EditVertex>,
    pub(super) indices: Vec<u32>,
    /// Per triangle of the surface, whether it survived; `None` when all did.
    pub(super) kept: Option<Vec<bool>>,
}

/// A surface with its qualifying rims capped, and what the run counted.
struct FillRun {
    surface: CappedSurface,
    stats: FillLoopStats,
    healed_rims: usize,
}

/// Heal the cut line of `mesh`, walk its rims and cap the ones that qualify.
///
/// With `mark` the mesh is the region around an operator's mark and a rim
/// qualifies when the mark holds it; without, the mesh is the whole subject and
/// every rim but the scan border qualifies.
fn cap_rims(
    mesh: &MeshEditBuffers,
    mut mark: Option<MarkedFaces>,
    options: MeshEditOptions,
) -> Result<FillRun, MeshEditError> {
    let triangles = mesh.triangle_count();
    // Weld first, then decide refusal on the welded mesh. The heal flag alone
    // does not mean "welded": healing welds by full payload, so a soup whose
    // coincident corners differ in colour or UV merges nothing and the healing
    // pass would delete every triangle as an isolated nick.
    let welded = welded_soup(mesh, options.heal_boundary_rims)?;
    let mesh: &MeshEditBuffers = welded.as_ref().unwrap_or(mesh);
    ensure_weldable_soup(mesh)?;

    // Pre-clean the cut line (opt-in via `heal_boundary_rims`): drop dangling
    // needle and lone triangles and weld near-coincident boundary vertices, so
    // a jagged lasso cut yields rims a cap can close. Off by default, so the
    // buffers below stay byte-for-byte unchanged on the repair path.
    let marked = mark.as_ref().map(MarkedFaces::marked);
    let healing = if options.heal_boundary_rims {
        accept_rim_healing(
            mesh,
            super::holes_cleanup::heal_boundary_rims(mesh, marked.as_ref()),
        )
    } else {
        None
    };
    // Rim healing deletes triangles (dangling needles, lone faces, faces
    // collapsed by a weld). They count as removed, so `input - output` agrees
    // with the report and the operator can see that geometry was dropped.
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
    // What a surface lasso left hanging in the holes that are about to close
    // is part of the cut line too, and the rims run round it: it goes, each
    // piece one healed defect, and the rims are walked again without it.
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

    // Phase 3: fill the admitted rims.
    let trimmed = trim_rim_teeth(mesh, &admitted, &walked.owner_by_edge, mark.as_ref());
    let CappedRun { caps, teeth: tooth_faces } = cap_trimmed_rims(&trimmed, options, &mut stats)?;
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

/// The rims of a mesh, and which of them are to be capped.
struct RimWalk {
    /// The mesh the rims were walked on, where it is not the one given: the
    /// same faces with the boundary junctions split.
    split: Option<MeshEditBuffers>,
    owner_by_edge: DirectedEdgeOwners,
    /// Every rim with its perimeter in mm.
    loops: Vec<(Vec<usize>, f64)>,
    /// The rims to cap, as places in `loops`.
    admitted: Vec<usize>,
    /// What the walk and the gate counted.
    stats: FillLoopStats,
}

/// Walk the rims of `mesh` and gate them: with `mark` a rim is admitted when
/// the mark holds it, without when it is not the scan border.
fn walk_rims(
    mesh: &MeshEditBuffers,
    mark: Option<&MarkedFaces>,
    options: MeshEditOptions,
) -> Result<RimWalk, MeshEditError> {
    // Rims meeting at one vertex dead-end the walk (no unique successor), so each
    // boundary-junction vertex is duplicated per incident fan. A clean mesh
    // returns `None`, keeping the buffers below byte-for-byte unchanged and the
    // mark's per-face answers valid; region-edge corners are left alone, being
    // the cut, not a junction.
    let at_edge = mark.map(|mark| mark.edge_corners(mesh));
    let split = super::pinch::split_boundary_pinch_vertices(mesh, at_edge.as_deref())?
        .map(|(split, _)| split);
    let mesh = split.as_ref().unwrap_or(mesh);

    let (next_boundary_vertex, owner_by_edge, boundary_starts) = build_boundary_maps(mesh)?;
    let mut stats = FillLoopStats::default();

    // Phase 1: walk every loop first. Border protection needs all rim
    // perimeters before any fill decision can be made.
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

    // The scan-border guard applies only without a mark: an explicit mark is
    // operator intent and may close anything it holds.
    let border_guard = options.protect_scan_border && mark.is_none();
    let border_threshold = if border_guard {
        border_perimeter_threshold(mesh, &loops)
    } else {
        f64::INFINITY
    };

    // Phase 2: gate. A rim the mark does not hold is left open by request, not
    // because it is damaged, so it adds no warning.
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

/// Weld an STL-style triangle soup to shared topology on the Close Holes path
/// (`heal_boundary_rims`), and return `None` when nothing merged or on the
/// repair path. STL stores each corner as its own vertex, so in index space
/// every edge reads as a boundary. Without the weld the cut-line healing removes
/// one phantom nick per triangle and no real rim is found. Triangle order is
/// preserved, so a face selection stays valid.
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

/// The caps for the rims that closed, and the teeth those rims gave up.
struct CappedRun {
    caps: Caps,
    /// Ascending faces of the rims that took a cap.
    teeth: Vec<usize>,
}

/// Cap every trimmed rim that takes a cap. Returns the caps and, ascending,
/// the teeth of the rims that closed; the tallies go to `stats`.
fn cap_trimmed_rims(
    trimmed: &TrimmedRims,
    options: MeshEditOptions,
    stats: &mut FillLoopStats,
) -> Result<CappedRun, MeshEditError> {
    // Vertex-vertex adjacency of the surrounding surface gives the guard the
    // neighbourhood a cap could run into, and the triangle incidence gives each
    // cap the scan triangles at its rim, so the cap continues the surface
    // there. Both are built once and shared by every loop.
    let adjacency = build_vertex_adjacency(&trimmed.mesh);
    let incidence = VertexTriangleIncidence::build(&trimmed.mesh);
    let context = LoopFillContext {
        mesh: &trimmed.mesh,
        adjacency: &adjacency,
        incidence: &incidence,
    };
    let mut caps = Caps::default();
    let mut tooth_faces: Vec<usize> = Vec::new();
    for rim in &trimmed.rims {
        // Only a complete cap counts as a filled hole. A partial cap is never
        // emitted, so the caps only grow when the whole rim was triangulated.
        if triangulate_loop(&context, &rim.vertices, options, &mut caps)? {
            stats.filled += 1;
            tooth_faces.extend(&rim.removed_faces);
        } else {
            // No cap that keeps clear of the surface around the rim: skipped.
            stats.skipped_degenerate += 1;
        }
    }
    tooth_faces.sort_unstable();
    tooth_faces.dedup();
    Ok(CappedRun {
        caps,
        teeth: tooth_faces,
    })
}

/// Take a cut-line healing unless it removed every triangle.
///
/// The pre-clean can do that to a soup whose coincident corners carry different
/// payloads: nothing welds, every triangle reads as an isolated nick, and the
/// whole mesh is deleted. Refusing the destructive result leaves the caller's
/// mesh intact; the filler then walks the original buffers.
fn accept_rim_healing(
    mesh: &MeshEditBuffers,
    outcome: Option<RimHealOutcome>,
) -> Option<RimHealOutcome> {
    outcome.filter(|outcome| !outcome.mesh.indices.is_empty() || mesh.indices.is_empty())
}

