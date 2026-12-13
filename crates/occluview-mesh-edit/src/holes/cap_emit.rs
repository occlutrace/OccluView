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

/// Rims at or above this many edges try a shaped cap first.
const MIN_SHAPED_LOOP: usize = 8;

/// Rims longer than this skip the planar shaped base and use the membrane.
const MAX_PLANAR_LOOP: usize = 4096;

/// Triangles and generated vertices of one run's caps.
#[derive(Default)]
pub(super) struct Caps {
    pub(super) indices: Vec<u32>,
    pub(super) vertices: Vec<EditVertex>,
}

/// The mesh plus shared vertex adjacency and triangle incidence.
pub(super) struct LoopFillContext<'a> {
    pub(super) mesh: &'a MeshEditBuffers,
    pub(super) adjacency: &'a [Vec<usize>],
    pub(super) incidence: &'a VertexTriangleIncidence,
}

/// One rim being capped: ring order, positions, and surrounding surface.
struct Rim<'a> {
    vertices: &'a [usize],
    positions: Vec<Vec3>,
    neighbourhood: HashSet<usize>,
    /// What the scan adds across each rim edge.
    support: Vec<RimSupport>,
    taken: TakenTriangles,
}

/// Triangulate and emit one boundary loop: `true` when a complete cap was
/// emitted, `false` when the loop was skipped. A cap is never partial and never
/// reuses a surface triangle.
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

    if !ear.is_empty()
        && loop_len < MIN_SHAPED_LOOP
        && !plain_cap_collides(context, &rim, &ear, caps)
    {
        emit_plain_cap(caps, boundary_loop, &ear)?;
        return Ok(true);
    }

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

    // Hierarchical membrane so the largest rims still get a watertight cover.
    let membrane = if rim_is_simple_3d(&rim.positions) {
        min_weight_triangulation_hierarchical(&rim.positions, &rim.support, &rim.taken)
    } else {
        None
    };

    // A folded rim has no planar base, so refine and shape the membrane.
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

    let ear_lid = (!ear.is_empty()).then_some(ear);
    for cap in [membrane.as_ref(), ear_lid.as_ref()].into_iter().flatten() {
        if !plain_cap_collides(context, &rim, cap, caps) {
            emit_plain_cap(caps, boundary_loop, cap)?;
            return Ok(true);
        }
    }

    Ok(false)
}

/// Whether a cap doubles a surface triangle or pierces itself or the surface.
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

/// Neighbour rings that give way when a vertex runs into something.
const RELAX_RINGS: usize = 2;

/// Rounds a cap may give way before it is refused.
const MAX_RELAX_ROUNDS: usize = 8;

/// Relaxation sweeps per round.
const MAX_RELAX_SWEEPS: usize = 400;

/// Relax a shaped cap clear of itself and the surface around its rim.
/// Returns the generated positions, or `None` when it cannot be settled.
fn settle_cap(
    context: &LoopFillContext<'_>,
    rim: &Rim<'_>,
    triangles: &[[usize; 3]],
    generated_base: usize,
    mut interior: Vec<Vec3>,
) -> Option<Vec<Vec3>> {
    let rim_len = rim.vertices.len();
    let mut gave_way = vec![false; interior.len()];
    // Built lazily: most caps never run into anything.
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
        // Vertices of piercing triangles give way, with the rings around them.
        let mut front: Vec<usize> = piercing
            .iter()
            .flat_map(|&triangle| triangles[triangle])
            .filter_map(|local| local.checked_sub(rim_len))
            .collect();
        // A vertex that still pierces gets more room every round.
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

        // Relax every given-way vertex to the midpoint of its neighbours.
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

/// Refine a rim-only cap, shape it, settle it, then emit it.
/// Returns `false` when the cap duplicates a surface triangle or cannot be settled.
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
    // A base that duplicates a scan triangle is dropped before shaping.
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
