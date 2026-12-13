use crate::cap_fair::{Continuity, RimSupport, shape_cap};
use crate::cap_guard::{
    candidate_pierces, cap_duplicates_surface, piercing_cap_triangles, CapCandidate,
    VertexTriangleIncidence,
};
use crate::cap_minweight::{min_weight_triangulation_hierarchical, rim_is_simple_3d};
use crate::cap_refine::{refine_cap, CapDomain};
use crate::cap_support::{rim_neighbourhood, rim_outside_support, rim_taken_triangles, TakenTriangles};
use crate::holes_walk::{ear_clip_cap, push_cap_index, vertex_position};
use crate::numeric::count_as_f32;
use crate::{EditVertex, MeshEditBuffers, MeshEditError, MeshEditOptions};
use glam::Vec3;
use std::collections::HashSet;

/// Rims at or above this many edges are tried as shaped caps first, refined
/// with generated interior vertices on the surface that continues the scan.
/// Smaller rims try the planar ear clip first.
const MIN_SHAPED_LOOP: usize = 8;

/// Rims longer than this are not refined in their own plane: their shaped base
/// is the projection-free membrane. Real lasso cuts produce 200-1000-edge rims,
/// and the raw membrane on one is full of near-folded creases, so a shaped cap
/// must cover them. Refinement cost is held by `cap_refine`'s interior-vertex
/// budget (its target edge scale coarsens for large rims), so this is only a
/// safety valve against pathological mega-rims.
const MAX_PLANAR_LOOP: usize = 4096;

/// The caps of one run: their triangles, and the vertices generated for them,
/// which take their places after the surface's own.
#[derive(Default)]
pub(super) struct Caps {
    pub(super) indices: Vec<u32>,
    pub(super) vertices: Vec<EditVertex>,
}

/// The surrounding mesh plus its precomputed vertex adjacency and triangle
/// incidence, shared by every loop fill in a run (adjacency gives a cap the
/// ring outside its rim; incidence backs the piercing guard).
pub(super) struct LoopFillContext<'a> {
    pub(super) mesh: &'a MeshEditBuffers,
    pub(super) adjacency: &'a [Vec<usize>],
    pub(super) incidence: &'a VertexTriangleIncidence,
}

/// One rim being capped: its vertices in ring order, their positions, and the
/// surface around it the guard checks a cap against.
struct Rim<'a> {
    vertices: &'a [usize],
    positions: Vec<Vec3>,
    neighbourhood: HashSet<usize>,
    /// What the scan adds at each rim edge, from the vertex of the same index
    /// to the next.
    support: Vec<RimSupport>,
    /// The triangles the surface already has on the rim's vertices.
    taken: TakenTriangles,
}

/// Triangulate and emit one boundary loop: `true` when a complete cap was emitted,
/// `false` when the loop was skipped. Tiny rims get the plain planar ear clip; larger
/// ones a shaped cap on the planar ear clip or the projection-free membrane (no planar
/// base past `MAX_PLANAR_LOOP`), then the minimum-weight membrane for rims simple in
/// 3D, then the flat ear lid, first non-piercing candidate winning. A cap is never
/// partial and never reuses a surface triangle, so a lone triangle's rim stays open.
pub(super) fn triangulate_loop(
    context: &LoopFillContext<'_>,
    boundary_loop: &[usize],
    options: MeshEditOptions,
    caps: &mut Caps,
) -> Result<bool, MeshEditError> {
    let mesh = context.mesh;
    let loop_len = boundary_loop.len();
    if loop_len < 3 {
        return Ok(false);
    }
    let rim = Rim {
        vertices: boundary_loop,
        positions: boundary_loop
            .iter()
            .map(|&vertex_index| vertex_position(mesh, vertex_index))
            .collect::<Result<_, _>>()?,
        neighbourhood: rim_neighbourhood(boundary_loop, context.adjacency),
        support: rim_outside_support(mesh, boundary_loop, context.incidence),
        taken: rim_taken_triangles(mesh, boundary_loop, context.incidence),
    };
    let ear = ear_clip_cap(mesh, boundary_loop)?;

    // 1) Tiny holes: the plain planar ear-clip fan, guarded.
    if !ear.is_empty()
        && loop_len < MIN_SHAPED_LOOP
        && !plain_cap_collides(context, &rim, &ear, caps)
    {
        emit_plain_cap(caps, boundary_loop, &ear)?;
        return Ok(true);
    }

    // 2) Larger holes: a shaped cap on the planar ear clip (bounded: a rim
    // past `MAX_PLANAR_LOOP` goes straight to the membrane).
    if !ear.is_empty()
        && (MIN_SHAPED_LOOP..=MAX_PLANAR_LOOP).contains(&loop_len)
        && emit_shaped_cap(
            context,
            &rim,
            (ear.clone(), CapDomain::Plane),
            options,
            caps,
        )?
    {
        return Ok(true);
    }

    // The hierarchical membrane splits rims past the DP leaf, so the largest
    // rims (thousands of edges) still get a full watertight cover.
    let membrane = if rim_is_simple_3d(&rim.positions) {
        min_weight_triangulation_hierarchical(&rim.positions, &rim.support, &rim.taken)
    } else {
        None
    };

    // A rim whose projection folds has no planar base, and the raw membrane is
    // a flat lid with no interior vertices to shape: refine the membrane and
    // shape that.
    if loop_len >= MIN_SHAPED_LOOP {
        if let Some(membrane) = membrane.as_ref() {
            if emit_shaped_cap(
                context,
                &rim,
                (membrane.clone(), CapDomain::Space),
                options,
                caps,
            )? {
                return Ok(true);
            }
        }
    }

    // 3) Plain guarded fallbacks, first non-piercing wins; the membrane first,
    // then the flat ear lid.
    let ear_lid = (!ear.is_empty()).then_some(ear);
    for cap in [membrane.as_ref(), ear_lid.as_ref()].into_iter().flatten() {
        if !plain_cap_collides(context, &rim, cap, caps) {
            emit_plain_cap(caps, boundary_loop, cap)?;
            return Ok(true);
        }
    }

    Ok(false)
}

/// Whether a candidate cap runs into the surface: it doubles a triangle the
/// surface has, or pierces itself or the surface around its rim.
fn cap_collides(
    context: &LoopFillContext<'_>,
    rim: &Rim<'_>,
    candidate: &CapCandidate<'_>,
) -> bool {
    cap_duplicates_surface(candidate.triangles, &rim.taken)
        || candidate_pierces(
            context.mesh,
            context.incidence,
            &rim.neighbourhood,
            candidate,
        )
}

/// [`cap_collides`] for a rim-only cap (no generated interior).
fn plain_cap_collides(
    context: &LoopFillContext<'_>,
    rim: &Rim<'_>,
    triangles: &[[usize; 3]],
    caps: &Caps,
) -> bool {
    cap_collides(
        context,
        rim,
        &CapCandidate {
            rim: rim.vertices,
            rim_positions: &rim.positions,
            generated: &[],
            generated_base: context.mesh.vertices.len() + caps.vertices.len(),
            triangles,
        },
    )
}

/// Emit a rim-only cap (local indices resolve directly into the rim).
fn emit_plain_cap(
    caps: &mut Caps,
    boundary_loop: &[usize],
    cap_triangles: &[[usize; 3]],
) -> Result<(), MeshEditError> {
    for triangle in cap_triangles {
        for &local in triangle {
            push_cap_index(&mut caps.indices, boundary_loop[local])?;
        }
    }
    Ok(())
}

/// Rings of cap vertices that give way with the vertices of a triangle that
/// runs into something, for every round the place has been at it: the place
/// itself, and room to come back from it.
const RELAX_RINGS: usize = 2;

/// Times a cap may give way before it is refused. Every round widens the
/// places that gave way by the vertices that still run into something; a cap
/// that needs more rounds than this is tangled all over, and no cap at all.
const MAX_RELAX_ROUNDS: usize = 8;

/// Sweeps a place that gave way is relaxed for (safety valve; the tolerance
/// exits earlier).
const MAX_RELAX_SWEEPS: usize = 400;

/// Make a shaped cap keep clear of itself and of the surface around its rim,
/// by letting it give way where it does not: there the cap becomes the
/// membrane, every vertex midway between its neighbours, held by the rim and
/// by the shaped cap around.
///
/// `interior` holds the positions of the cap's generated vertices. Returns the
/// positions to use, or `None` when the cap runs into something where no
/// vertex of its own can give way, or is tangled all over.
fn settle_cap(
    context: &LoopFillContext<'_>,
    rim: &Rim<'_>,
    triangles: &[[usize; 3]],
    generated_base: usize,
    mut interior: Vec<Vec3>,
) -> Option<Vec<Vec3>> {
    let rim_len = rim.vertices.len();
    let mut gave_way = vec![false; interior.len()];
    // Built when the cap first runs into something: most never do.
    let mut neighbours: Vec<Vec<usize>> = Vec::new();
    for round in 0..=MAX_RELAX_ROUNDS {
        let piercing = piercing_cap_triangles(
            context.mesh,
            context.incidence,
            &rim.neighbourhood,
            &CapCandidate {
                rim: rim.vertices,
                rim_positions: &rim.positions,
                generated: &interior,
                generated_base,
                triangles,
            },
        );
        if piercing.is_empty() {
            return Some(interior);
        }
        if round == MAX_RELAX_ROUNDS {
            break;
        }
        if neighbours.is_empty() {
            neighbours = vec![Vec::new(); interior.len()];
            for triangle in triangles {
                for side in 0..3 {
                    let (from, to) = (triangle[side], triangle[(side + 1) % 3]);
                    for (vertex, other) in [(from, to), (to, from)] {
                        if let Some(list) = vertex
                            .checked_sub(rim_len)
                            .and_then(|at| neighbours.get_mut(at))
                        {
                            if !list.contains(&other) {
                                list.push(other);
                            }
                        }
                    }
                }
            }
        }
        // The vertices of the triangles that run into something give way,
        // with the rings around them. A triangle on rim vertices alone has
        // none to give.
        let mut front: Vec<usize> = piercing
            .iter()
            .flat_map(|&triangle| triangles[triangle])
            .filter_map(|local| local.checked_sub(rim_len))
            .collect();
        // A place that gave way and still runs into something gets more room
        // every round.
        let rings = RELAX_RINGS * (round + 1);
        let mut widened = false;
        for ring in 0..=rings {
            let mut next = Vec::new();
            for at in front {
                if !std::mem::replace(&mut gave_way[at], true) {
                    widened = true;
                }
                if ring < rings {
                    next.extend(
                        neighbours[at]
                            .iter()
                            .filter_map(|&local| local.checked_sub(rim_len))
                            .filter(|&other| !gave_way[other]),
                    );
                }
            }
            front = next;
        }
        if !widened {
            break;
        }

        // Every vertex that gave way goes midway between its neighbours, in
        // a fixed order, until none moves any more.
        let relaxed: Vec<usize> = (0..interior.len()).filter(|&at| gave_way[at]).collect();
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for &point in &rim.positions {
            (lo, hi) = (lo.min(point), hi.max(point));
        }
        let tolerance = (hi - lo).max_element() * 1.0e-5;
        for _ in 0..MAX_RELAX_SWEEPS {
            let mut moved = 0.0_f32;
            for &at in &relaxed {
                let mut sum = Vec3::ZERO;
                for &local in &neighbours[at] {
                    sum += local
                        .checked_sub(rim_len)
                        .map_or_else(|| rim.positions[local], |other| interior[other]);
                }
                let midway = sum / count_as_f32(neighbours[at].len().max(1));
                moved = moved.max(midway.distance(interior[at]));
                interior[at] = midway;
            }
            if moved <= tolerance {
                break;
            }
        }
    }
    None
}

/// The full vertex payloads of a rim, in ring order.
fn rim_edit_vertices(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
) -> Result<Vec<EditVertex>, MeshEditError> {
    boundary_loop
        .iter()
        .map(|&vertex_index| {
            mesh.vertices
                .get(vertex_index)
                .copied()
                .ok_or_else(|| MeshEditError::MalformedMesh {
                    reason: format!(
                        "boundary loop vertex index {vertex_index} is out of range for \
                         vertex_count {}",
                        mesh.vertices.len()
                    ),
                })
        })
        .collect::<Result<_, _>>()
}

/// Refine a rim-only cap, give it a shape, keep it clear of the surface and emit
/// it. The shape is the thin plate that leaves the rim the way the scan arrives;
/// where that runs into the surface or into itself, the cap gives way there (see
/// [`settle_cap`]). A cap that cannot be settled is retried as the soap film
/// across the rim, and one that still cannot is left to the plain fallbacks. A
/// membrane with no interior vertices goes to the plain guarded path.
fn emit_shaped_cap(
    context: &LoopFillContext<'_>,
    rim: &Rim<'_>,
    (base, domain): (Vec<[usize; 3]>, CapDomain),
    options: MeshEditOptions,
    caps: &mut Caps,
) -> Result<bool, MeshEditError> {
    let mesh = context.mesh;
    let loop_len = rim.vertices.len();
    let mut cap = refine_cap(
        &rim_edit_vertices(mesh, rim.vertices)?,
        base,
        domain,
        &rim.taken,
        options.attribute_policy.generated_vertex_policy,
    );
    if cap.generated.is_empty() && domain == CapDomain::Space {
        return Ok(false);
    }

    let generated_base = mesh.vertices.len() + caps.vertices.len();
    // Whether the cap doubles a scan triangle is settled by its triangles, so
    // a base that does is dropped before any shape is computed for it.
    if cap_duplicates_surface(cap.triangles(), &rim.taken) {
        return Ok(false);
    }
    let accepted = [Continuity::Tangent, Continuity::Position]
        .into_iter()
        .find_map(|continuity| {
            let shaped = shape_cap(&rim.positions, &cap, &rim.support, continuity);
            settle_cap(context, rim, cap.triangles(), generated_base, shaped)
        });
    let Some(interior) = accepted else {
        return Ok(false);
    };
    for (vertex, position) in cap.generated.iter_mut().zip(interior) {
        vertex.position = position.to_array();
    }

    for triangle in cap.triangles() {
        for &local in triangle {
            let global = if local < loop_len {
                rim.vertices[local]
            } else {
                generated_base + (local - loop_len)
            };
            push_cap_index(&mut caps.indices, global)?;
        }
    }
    caps.vertices.extend(cap.generated);
    Ok(true)
}
