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

/// A sum of area-weighted face normals scales with the square of the file unit, so only a sum
/// that vanished is unusable.
fn smooth_normal_is_usable(normal: Vec3) -> bool {
    normal.is_finite() && normal.length_squared() > f32::MIN_POSITIVE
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

pub(super) fn repair_vertex_normals(vertices: &mut [Vertex], indices: &[u32]) {
    if vertices
        .iter()
        .all(|vertex| !normal_is_usable(vertex.normal))
    {
        write_smoothed_normals(vertices, indices);
        smooth_duplicate_position_normals(vertices);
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
                if smooth_normal_is_usable(*s) {
                    let a = Vec3::from_array(vertex.normal).normalize_or_zero();
                    let b = s.normalize_or_zero();
                    if a.length_squared() > f32::EPSILON && b.length_squared() > f32::EPSILON {
                        total += 1;
                        if a.dot(b) < 0.85 {
                            disagree += 1;
                        }
                    }
                }
            }
            if total > 0 && disagree * 4 > total {
                for (vertex, s) in vertices.iter_mut().zip(smooth) {
                    if smooth_normal_is_usable(s) {
                        vertex.normal = s.normalize().to_array();
                    }
                }
            }
        }
        smooth_duplicate_position_normals(vertices);
        return;
    }

    let normals = smooth_normals(vertices, indices);
    for (vertex, normal) in vertices.iter_mut().zip(normals) {
        if !normal_is_usable(vertex.normal) {
            vertex.normal = if smooth_normal_is_usable(normal) {
                normal.normalize().to_array()
            } else {
                Vec3::Z.to_array()
            };
        }
    }
    smooth_duplicate_position_normals(vertices);
}

fn write_smoothed_normals(vertices: &mut [Vertex], indices: &[u32]) {
    let normals = smooth_normals(vertices, indices);
    for (vertex, normal) in vertices.iter_mut().zip(normals) {
        vertex.normal = if smooth_normal_is_usable(normal) {
            normal.normalize().to_array()
        } else {
            Vec3::Z.to_array()
        };
    }
}

fn smooth_normals(vertices: &[Vertex], indices: &[u32]) -> Vec<Vec3> {
    accumulate_smooth_normals(vertices.len(), indices, |index| {
        vertices
            .get(index)
            .map(|vertex| Vec3::from_array(vertex.position))
    })
}

fn smooth_duplicate_position_normals(vertices: &mut [Vertex]) {
    if vertices.is_empty() {
        return;
    }

    if u32::try_from(vertices.len()).is_err() {
        return;
    }
    let to_mm = grouping_scale(vertices);
    let mut keyed: Vec<([i32; 3], u32)> = vertices
        .iter()
        .enumerate()
        .map(|(index, vertex)| {
            let position_mm = Vec3::from_array(vertex.position) * to_mm;
            #[allow(
                clippy::cast_possible_truncation,
                reason = "the length was just checked against u32::MAX"
            )]
            (position_key(position_mm.to_array()), index as u32)
        })
        .collect();
    keyed.par_sort_unstable();

    let mut source_normals: Vec<Vec3> = vertices
        .iter()
        .map(|vertex| {
            let normal = Vec3::from_array(vertex.normal);
            if normal.is_finite() && normal.length_squared() > f32::EPSILON {
                normal.normalize()
            } else {
                Vec3::ZERO
            }
        })
        .collect();

    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut run_start = 0usize;
    for i in 1..=keyed.len() {
        if i == keyed.len() || keyed[i].0 != keyed[run_start].0 {
            if i - run_start > 1 {
                runs.push((run_start, i));
            }
            run_start = i;
        }
    }

    let duplicated: usize = runs.iter().map(|&(start, end)| end - start).sum();
    let mut slots: Vec<Vec3> = vec![Vec3::ZERO; duplicated];
    let mut run_slices: Vec<(usize, &mut [Vec3])> = Vec::with_capacity(runs.len());
    {
        let mut rest: &mut [Vec3] = &mut slots;
        for &(start, end) in &runs {
            let (piece, tail) = rest.split_at_mut(end - start);
            run_slices.push((start, piece));
            rest = tail;
        }
    }

    run_slices.into_par_iter().for_each(|(start, out)| {
        let end = start + out.len();
        average_duplicate_run(&keyed[start..end], &source_normals, out);
    });

    let mut written = 0usize;
    for &(start, end) in &runs {
        for (slot, &(_, index)) in slots[written..written + (end - start)]
            .iter()
            .zip(&keyed[start..end])
        {
            if slot.length_squared() > f32::EPSILON {
                source_normals[index as usize] = *slot;
            }
        }
        written += end - start;
    }

    for (vertex, normal) in vertices.iter_mut().zip(source_normals) {
        if smooth_normal_is_usable(normal) {
            vertex.normal = normal.to_array();
        }
    }
}

/// Factor from file units to millimeters for grouping positions. A mesh under one unit across
/// reads as meters, as in the glTF unit suggestion; grouping its raw coordinates would join
/// vertices two millimeters apart.
fn grouping_scale(vertices: &[Vertex]) -> f32 {
    let (low, high) = vertices
        .iter()
        .map(|vertex| Vec3::from_array(vertex.position))
        .filter(|position| position.is_finite())
        .fold(
            (Vec3::INFINITY, Vec3::NEG_INFINITY),
            |(low, high), position| (low.min(position), high.max(position)),
        );
    if (high - low).max_element() < 1.0 {
        1000.0
    } else {
        1.0
    }
}

fn average_duplicate_run(members: &[([i32; 3], u32)], source_normals: &[Vec3], out: &mut [Vec3]) {
    average_duplicate_normal_group(
        members.len(),
        |slot| source_normals[members[slot].1 as usize],
        out,
    );
}

#[cfg(test)]
mod tests;
