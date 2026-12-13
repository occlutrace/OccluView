use super::Vertex;
use glam::Vec3;
use occluview_geometry::{accumulate_smooth_normals, average_duplicate_normal_group};
#[cfg(test)]
use occluview_geometry::{DUPLICATE_NORMAL_DOT, MAX_PAIRWISE_DUPLICATE_GROUP};
use rayon::prelude::*;

// The welding key and tolerance live in `occluview-geometry`, shared with
// `occluview-mesh-edit`: one key must decide which vertices share a normal at
// load and after every edit, or a scan changes shading when it is first touched.
use occluview_geometry::coincident_position_key as position_key;

fn normal_is_usable(normal: [f32; 3]) -> bool {
    let n = Vec3::from_array(normal);
    n.is_finite() && n.length_squared() > f32::EPSILON
}

/// Give normals to a mesh that arrived without any.
///
/// Returns without touching the mesh if any vertex already carries a usable
/// normal, so a partially normalised file keeps its zero rows; use
/// [`repair_missing_normals`] for that case.
pub(super) fn fill_absent_normals(vertices: &mut [Vertex], indices: &[u32]) {
    if vertices
        .iter()
        .any(|vertex| normal_is_usable(vertex.normal))
    {
        return;
    }
    write_smoothed_normals(vertices, indices);
}

/// Fill absent normals, replace flat per-facet normals on meshes over 100
/// vertices, then average across coincident positions.
pub(super) fn repair_missing_normals(vertices: &mut [Vertex], indices: &[u32]) {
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
        // STL-like writers give one flat normal per facet, which produces
        // faceted highlights. On meshes over 100 vertices, replace them with the
        // smooth normal when more than a quarter of the vertices disagree
        // (dot < 0.85).
        if vertices.len() > 100 {
            let smooth = smooth_normals(vertices, indices);
            let mut disagree = 0usize;
            let mut total = 0usize;
            for (vertex, s) in vertices.iter().zip(&smooth) {
                if s.length_squared() > f32::EPSILON {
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
                    if s.length_squared() > f32::EPSILON {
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
        if !normal_is_usable(vertex.normal) && normal.length_squared() > f32::EPSILON {
            vertex.normal = normal.normalize().to_array();
        }
    }
    smooth_duplicate_position_normals(vertices);
}

fn write_smoothed_normals(vertices: &mut [Vertex], indices: &[u32]) {
    let normals = smooth_normals(vertices, indices);
    for (vertex, normal) in vertices.iter_mut().zip(normals) {
        vertex.normal = if normal.length_squared() > f32::EPSILON {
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

    // Sort by `(position key, vertex index)`. Equal keys form a contiguous run
    // in ascending vertex order, which fixes the floating-point summation order
    // used below.
    if u32::try_from(vertices.len()).is_err() {
        return;
    }
    let mut keyed: Vec<([i32; 3], u32)> = vertices
        .iter()
        .enumerate()
        .map(|(index, vertex)| {
            // Exact: the length was just checked against `u32::MAX`.
            #[allow(clippy::cast_possible_truncation)]
            (position_key(vertex.position), index as u32)
        })
        .collect();
    keyed.par_sort_unstable();

    // Holds each vertex's normalized normal; group results are written back
    // only after the parallel pass has finished reading it.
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

    // Find contiguous equal-key runs (duplicate-position groups). This is a
    // cheap linear scan next to the O(n log n) sort above. Single-member runs
    // need no averaging: the array already holds their normalized normal.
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

    // Runs write disjoint slots. `Vec3::ZERO` means the member keeps its own
    // normal; every written value is normalized.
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
        if normal.length_squared() > f32::EPSILON {
            vertex.normal = normal.to_array();
        }
    }
}

/// Average one run of coincident vertices into `out`, one slot per member.
///
/// `Vec3::ZERO` is left where a member keeps its own normal; every value
/// written is normalized, so zero is unambiguous.
fn average_duplicate_run(members: &[([i32; 3], u32)], source_normals: &[Vec3], out: &mut [Vec3]) {
    average_duplicate_normal_group(
        members.len(),
        |slot| source_normals[members[slot].1 as usize],
        out,
    );
}

#[cfg(test)]
mod tests;
