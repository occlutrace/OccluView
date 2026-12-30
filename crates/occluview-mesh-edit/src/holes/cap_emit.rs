//! Cap construction for one admitted rim: triangulate, refine, shape to the scan, relax and emit.

use std::collections::HashSet;

use glam::{DVec3, Vec3};

use crate::cap::fair::{Continuity, RimSupport, shape_cap};
use crate::cap::guard::{
    CapCandidate, candidate_pierces, cap_duplicates_surface, piercing_cap_triangles,
};
use crate::cap::minweight::{min_weight_triangulation_hierarchical, rim_is_simple_3d};
use crate::cap::refine::{CapDomain, refine_cap};
use crate::cap::support::{
    TakenTriangles, VertexTriangleIncidence, rim_neighbourhood, rim_outside_support,
    rim_taken_triangles,
};
use crate::holes::earclip::ear_clip_cap;
use crate::holes::walk::vertex_position;
use crate::model::numeric::count_as_f32;
use crate::{EditVertex, MeshEditBuffers, MeshEditError, MeshEditOptions};

/// Rims at least this long try shaped caps first; shorter rims try only a plain cap.
const MIN_SHAPED_LOOP: usize = 8;

/// Rims longer than this skip the planar shaped base and try the 3D membrane first.
const MAX_PLANAR_LOOP: usize = 4096;

const RELAX_RINGS: usize = 2;

const MAX_RELAX_ROUNDS: usize = 8;

const MAX_RELAX_SWEEPS: usize = 400;

#[derive(Default)]
pub(super) struct Caps {
    pub(super) indices: Vec<u32>,
    pub(super) vertices: Vec<EditVertex>,
}

fn push_cap_index(new_indices: &mut Vec<u32>, global: usize) -> Result<(), MeshEditError> {
    new_indices.push(
        u32::try_from(global).map_err(|_| MeshEditError::MalformedMesh {
            reason: "boundary loop vertex index exceeds u32::MAX".to_string(),
        })?,
    );
    Ok(())
}

pub(super) struct LoopFillContext<'a> {
    pub(super) mesh: &'a MeshEditBuffers,
    pub(super) adjacency: &'a [Vec<usize>],
    pub(super) incidence: &'a VertexTriangleIncidence,
}

struct Rim<'a> {
    vertices: &'a [usize],
    positions: Vec<Vec3>,
    neighbourhood: HashSet<usize>,
    support: Vec<RimSupport>,
    taken: TakenTriangles,
}

/// Triangulate and emit one boundary loop in ring order; appends only complete
/// caps and is `false` when every candidate is refused.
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
    let positions = boundary_loop
        .iter()
        .map(|&vertex_index| vertex_position(mesh, vertex_index))
        .collect::<Result<Vec<_>, _>>()?;
    // No candidate, ear clipped or shaped, may close a rim that crosses itself.
    if !rim_is_simple_3d(&positions) {
        return Ok(false);
    }
    let rim = Rim {
        vertices: boundary_loop,
        positions,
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

    let membrane = min_weight_triangulation_hierarchical(&rim.positions, &rim.support, &rim.taken);

    if loop_len >= MIN_SHAPED_LOOP
        && let Some(membrane) = membrane.as_ref()
        && emit_shaped_cap(
            context,
            &rim,
            (membrane.clone(), CapDomain::Space),
            options,
            caps,
        )?
    {
        return Ok(true);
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

fn local_neighbours(
    triangles: &[[usize; 3]],
    interior_len: usize,
    rim_len: usize,
) -> Vec<Vec<usize>> {
    let mut neighbours = vec![Vec::new(); interior_len];
    for triangle in triangles {
        for side in 0..3 {
            let (from, to) = (triangle[side], triangle[(side + 1) % 3]);
            for (vertex, other) in [(from, to), (to, from)] {
                if let Some(list) = vertex
                    .checked_sub(rim_len)
                    .and_then(|at| neighbours.get_mut(at))
                    && !list.contains(&other)
                {
                    list.push(other);
                }
            }
        }
    }
    neighbours
}

/// Relax a shaped cap clear of itself and the surface; `None` when it cannot settle.
fn settle_cap(
    context: &LoopFillContext<'_>,
    rim: &Rim<'_>,
    triangles: &[[usize; 3]],
    generated_base: usize,
    mut interior: Vec<Vec3>,
) -> Option<Vec<Vec3>> {
    if interior.iter().any(|point| !point.is_finite()) {
        return None;
    }
    let rim_len = rim.vertices.len();
    let mut gave_way = vec![false; interior.len()];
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
            neighbours = local_neighbours(triangles, interior.len(), rim_len);
        }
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
        relax_positions(
            &rim.positions,
            &neighbours,
            rim_len,
            &relaxed,
            &mut interior,
        );
        if interior.iter().any(|point| !point.is_finite()) {
            return None;
        }
    }
    None
}

fn relax_positions(
    rim_positions: &[Vec3],
    neighbours: &[Vec<usize>],
    rim_len: usize,
    relaxed: &[usize],
    interior: &mut [Vec3],
) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for &point in rim_positions {
        (lo, hi) = (lo.min(point), hi.max(point));
    }
    let tolerance = (hi - lo).max_element() * 1.0e-5;
    for _ in 0..MAX_RELAX_SWEEPS {
        let mut moved = 0.0_f32;
        for &at in relaxed {
            let mut sum = DVec3::ZERO;
            for &local in &neighbours[at] {
                sum += local
                    .checked_sub(rim_len)
                    .map_or_else(|| rim_positions[local], |other| interior[other])
                    .as_dvec3();
            }
            let midway = (sum / f64::from(count_as_f32(neighbours[at].len().max(1)))).as_vec3();
            moved = moved.max(midway.distance(interior[at]));
            interior[at] = midway;
        }
        if moved <= tolerance {
            break;
        }
    }
}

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

/// Refine, shape, settle and emit a rim-only cap; `false` when it is refused.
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
    // A space cap with no interior vertex is the plain membrane, tried below.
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
    if interior.len() != cap.generated.len() || interior.iter().any(|point| !point.is_finite()) {
        return Ok(false);
    }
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

#[cfg(test)]
mod tests;
