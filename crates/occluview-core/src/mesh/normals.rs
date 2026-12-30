//! Normal repair and smoothed normal generation for meshes.

use glam::Vec3;
use rayon::prelude::*;

use occluview_geometry::coincident_position_key as position_key;
use occluview_geometry::{accumulate_smooth_normals, average_duplicate_normal_group};

use super::Vertex;

fn normal_is_usable(normal: [f32; 3]) -> bool {
    let n = Vec3::from_array(normal);
    n.is_finite() && n.length_squared() > f32::EPSILON
}

/// Unit vector along a sum of area-weighted face normals, which scales with the square of the
/// file unit: it is divided by its largest component first, so no length squared overflows or
/// vanishes. `None` for a zero or non-finite sum.
pub(super) fn unit_of_sum(sum: Vec3) -> Option<Vec3> {
    let largest = sum.abs().max_element();
    (sum.is_finite() && largest > 0.0).then(|| (sum / largest).normalize())
}

pub(super) fn fill_absent_normals(vertices: &mut [Vertex], indices: &[u32]) {
    if vertices
        .iter()
        .any(|vertex| normal_is_usable(vertex.normal))
    {
        return;
    }
    write_smoothed_normals(vertices, indices);
}

pub(super) fn repair_vertex_normals(vertices: &mut [Vertex], indices: &[u32], mm_per_unit: f32) {
    if vertices
        .iter()
        .all(|vertex| !normal_is_usable(vertex.normal))
    {
        write_smoothed_normals(vertices, indices);
        smooth_duplicate_position_normals(vertices, mm_per_unit);
        return;
    }

    if vertices
        .iter()
        .all(|vertex| normal_is_usable(vertex.normal))
    {
        // STL writers emit one flat normal per facet.
        if vertices.len() > 100 {
            let smooth = smooth_normals(vertices, indices);
            let mut disagree = 0usize;
            let mut total = 0usize;
            for (vertex, s) in vertices.iter().zip(&smooth) {
                if let Some(b) = unit_of_sum(*s) {
                    let a = Vec3::from_array(vertex.normal).normalize_or_zero();
                    if a.length_squared() > f32::EPSILON {
                        total += 1;
                        if a.dot(b) < 0.85 {
                            disagree += 1;
                        }
                    }
                }
            }
            if total > 0 && disagree * 4 > total {
                for (vertex, s) in vertices.iter_mut().zip(smooth) {
                    if let Some(unit) = unit_of_sum(s) {
                        vertex.normal = unit.to_array();
                    }
                }
            }
        }
        smooth_duplicate_position_normals(vertices, mm_per_unit);
        return;
    }

    let normals = smooth_normals(vertices, indices);
    for (vertex, normal) in vertices.iter_mut().zip(normals) {
        if !normal_is_usable(vertex.normal) {
            vertex.normal = unit_of_sum(normal).unwrap_or(Vec3::Z).to_array();
        }
    }
    smooth_duplicate_position_normals(vertices, mm_per_unit);
}

fn write_smoothed_normals(vertices: &mut [Vertex], indices: &[u32]) {
    let normals = smooth_normals(vertices, indices);
    for (vertex, normal) in vertices.iter_mut().zip(normals) {
        vertex.normal = unit_of_sum(normal).unwrap_or(Vec3::Z).to_array();
    }
}

fn smooth_normals(vertices: &[Vertex], indices: &[u32]) -> Vec<Vec3> {
    accumulate_smooth_normals(vertices.len(), indices, |index| {
        vertices
            .get(index)
            .map(|vertex| Vec3::from_array(vertex.position))
    })
}

/// Sorted keys handled per pass, which bounds the scratch memory of the averaging.
const JOIN_BATCH: usize = 1 << 20;

pub(super) fn smooth_duplicate_position_normals(vertices: &mut [Vertex], mm_per_unit: f32) {
    if vertices.is_empty() || u32::try_from(vertices.len()).is_err() {
        return;
    }
    let mut keyed: Vec<([i32; 3], u32)> = vertices
        .par_iter()
        .enumerate()
        .map(|(index, vertex)| {
            let position_mm = Vec3::from_array(vertex.position) * mm_per_unit;
            #[allow(
                clippy::cast_possible_truncation,
                reason = "the length was just checked against u32::MAX"
            )]
            (position_key(position_mm.to_array()), index as u32)
        })
        .collect();
    keyed.par_sort_unstable();

    vertices.par_iter_mut().for_each(|vertex| {
        let normal = Vec3::from_array(vertex.normal);
        if normal.is_finite() && normal.length_squared() > f32::EPSILON {
            let unit = normal.normalize();
            if unit.is_finite() && unit != Vec3::ZERO {
                vertex.normal = unit.to_array();
            }
        }
    });
    average_shared_positions(vertices, &keyed, JOIN_BATCH);
}

type SharedRun<'a> = (&'a [([i32; 3], u32)], &'a mut [Vec3]);

/// Average the unit normals of each run of equal keys, a batch of whole runs at a time.
fn average_shared_positions(vertices: &mut [Vertex], keyed: &[([i32; 3], u32)], batch: usize) {
    let mut slots: Vec<Vec3> = Vec::new();
    let mut rest = keyed;
    while !rest.is_empty() {
        let mut end = batch.min(rest.len());
        while end < rest.len() && rest[end].0 == rest[end - 1].0 {
            end += 1;
        }
        let (now, later) = rest.split_at(end);
        rest = later;

        slots.clear();
        slots.resize(now.len(), Vec3::ZERO);
        let mut runs: Vec<SharedRun<'_>> = Vec::new();
        let mut free: &mut [Vec3] = &mut slots;
        for members in now.chunk_by(|a, b| a.0 == b.0) {
            let (out, tail) = std::mem::take(&mut free).split_at_mut(members.len());
            free = tail;
            if members.len() > 1 {
                runs.push((members, out));
            }
        }

        let source = &*vertices;
        runs.into_par_iter()
            .for_each(|(members, out)| average_duplicate_run(members, source, out));

        for (slot, &(_, index)) in slots.iter().zip(now) {
            if slot.length_squared() > f32::EPSILON {
                vertices[index as usize].normal = slot.to_array();
            }
        }
    }
}

/// What a corner adds to the average at its position: nothing when its length cannot be squared.
pub(super) fn averaging_source(normal: [f32; 3]) -> Vec3 {
    let normal = Vec3::from_array(normal);
    let length_squared = normal.length_squared();
    if length_squared.is_finite() && length_squared > f32::EPSILON {
        normal
    } else {
        Vec3::ZERO
    }
}

fn average_duplicate_run(members: &[([i32; 3], u32)], vertices: &[Vertex], out: &mut [Vec3]) {
    average_duplicate_normal_group(
        members.len(),
        |slot| averaging_source(vertices[members[slot].1 as usize].normal),
        out,
    );
}

#[cfg(test)]
mod tests;
