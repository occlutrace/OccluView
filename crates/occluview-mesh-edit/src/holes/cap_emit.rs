//! Cap construction for one admitted rim: choose a base triangulation, refine and shape
//! it against the scan, relax it clear of the surrounding surface, and emit the result.
//!
//! Order of attempts: a plain ear-clip lid below `MIN_SHAPED_LOOP` edges; a refined cap
//! from the planar ear clip up to `MAX_PLANAR_LOOP`; a refined membrane from the
//! hierarchical minimum-weight triangulation; then a plain membrane or ear-clip lid. A
//! candidate that duplicates a surface triangle or pierces itself or the surface is refused.

use std::collections::HashSet;

use glam::Vec3;

use crate::cap_fair::{Continuity, RimSupport, shape_cap};
use crate::cap_guard::{
    candidate_pierces, cap_duplicates_surface, piercing_cap_triangles, CapCandidate,
};
use crate::cap_minweight::{min_weight_triangulation_hierarchical, rim_is_simple_3d};
use crate::cap_refine::{refine_cap, CapDomain};
use crate::cap_support::{
    rim_neighbourhood, rim_outside_support, rim_taken_triangles, TakenTriangles,
    VertexTriangleIncidence,
};
use crate::numeric::count_as_f32;
use crate::{EditVertex, MeshEditBuffers, MeshEditError, MeshEditOptions};

use super::earclip::ear_clip_cap;

/// Rims at least this long are tried as a shaped cap first; shorter rims start with a
/// plain lid.
const MIN_SHAPED_LOOP: usize = 8;

/// Rims longer than this skip the planar shaped base and start from the 3D membrane:
/// the planar base measures in the projection onto the rim plane, which folds for a rim
/// spanning a large curved region.
const MAX_PLANAR_LOOP: usize = 4096;

/// Neighbor rings that give way when a vertex runs into something.
const RELAX_RINGS: usize = 2;

/// Relaxation rounds before the cap is refused.
const MAX_RELAX_ROUNDS: usize = 8;

/// Smoothing sweeps per round; a round stops early once no vertex moves more than the
/// tolerance.
const MAX_RELAX_SWEEPS: usize = 400;

/// Indices and generated vertices appended by the caps of one fill run.
#[derive(Default)]
pub(super) struct Caps {
    pub(super) indices: Vec<u32>,
    pub(super) vertices: Vec<EditVertex>,
}

/// The mesh being capped and the adjacency and incidence shared by every rim.
pub(super) struct LoopFillContext<'a> {
    pub(super) mesh: &'a MeshEditBuffers,
    pub(super) adjacency: &'a [Vec<usize>],
    pub(super) incidence: &'a VertexTriangleIncidence,
}

/// One rim under triangulation: ring vertices, positions, guard neighborhood and taken
/// surface triangles.
struct Rim<'a> {
    vertices: &'a [usize],
    positions: Vec<Vec3>,
    neighbourhood: HashSet<usize>,
    /// Vertices of each rim edge's support.
    support: Vec<RimSupport>,
    /// Surface triangles on the rim, as sorted local triples.
    taken: TakenTriangles,
}

/// Triangulate and emit one boundary loop. Candidates are tried in the order stated in
/// the module doc; one that duplicates a surface triangle or pierces itself or the
/// surface is not emitted. Appends only a complete cap to `caps`; `false` when every
/// candidate was refused.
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
            .map(|&vertex_index| mesh.vertex_position(vertex_index))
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

    // Membrane fallback for rims the planar base cannot cover.
    let membrane = if rim_is_simple_3d(&rim.positions) {
        min_weight_triangulation_hierarchical(&rim.positions, &rim.support, &rim.taken)
    } else {
        None
    };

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

/// Append `cap_triangles`, in local rim indices, to `caps`.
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

/// Push `global` as a `u32` index; `MalformedMesh` past `u32::MAX`.
fn push_cap_index(new_indices: &mut Vec<u32>, global: usize) -> Result<(), MeshEditError> {
    new_indices.push(
        u32::try_from(global).map_err(|_| MeshEditError::MalformedMesh {
            reason: "boundary loop vertex index exceeds u32::MAX".to_string(),
        })?,
    );
    Ok(())
}

/// Relax a shaped cap clear of itself and the surface within two rings of the rim;
/// `None` when it cannot settle.
fn settle_cap(
    context: &LoopFillContext<'_>,
    rim: &Rim<'_>,
    triangles: &[[usize; 3]],
    generated_base: usize,
    mut interior: Vec<Vec3>,
) -> Option<Vec<Vec3>> {
    let rim_len = rim.vertices.len();
    let mut gave_way = vec![false; interior.len()];
    // Built lazily: only a cap that pierces needs them.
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
        // Vertices of piercing triangles give way, with surrounding rings.
        let mut front: Vec<usize> = piercing
            .iter()
            .flat_map(|&triangle| triangles[triangle])
            .filter_map(|local| local.checked_sub(rim_len))
            .collect();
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

/// Copies of the rim's edit vertices, in ring order; attributes are kept.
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

/// Refine, shape, settle and emit a rim-only cap; `false` when it is refused. Tries
/// tangent continuity first, then position only.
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
    // A space membrane without interior vertices is the plain membrane below.
    if cap.generated.is_empty() && domain == CapDomain::Space {
        return Ok(false);
    }

    let generated_base = mesh.vertices.len() + caps.vertices.len();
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
