//! Orient triangles per connected component and flip closed ones outward by signed volume.

use crate::topology::seams::Surface;
use std::collections::VecDeque;

use super::{Components, EdgeIncidence, RepairReport, edge_faces, position_f64, triangle_area_f64};
use crate::MeshEditBuffers;

pub(super) fn run(
    surface: &mut Surface,
    components: &Components,
    incidence: &[EdgeIncidence],
    report: &mut RepairReport,
) {
    let mesh = &surface.mesh;
    let triangle_count = mesh.triangle_count();
    if triangle_count == 0 {
        return;
    }
    let mut flip = vec![false; triangle_count];
    let mut visited = vec![false; triangle_count];

    for members in &components.members {
        propagate_orientation(mesh, incidence, members[0], &mut visited, &mut flip);
        flip_to_dominant_side(mesh, members, &mut flip);
        report.reoriented_triangles += members.iter().filter(|&&t| flip[t]).count();
    }

    let closed = closed_component_mask(components, incidence);
    for (component, members) in components.members.iter().enumerate() {
        if !closed[component] {
            continue;
        }
        if six_times_signed_volume(mesh, members, &flip) < 0.0 {
            for &triangle in members {
                flip[triangle] = !flip[triangle];
            }
            report.flipped_components += 1;
        }
    }

    for (triangle, &flagged) in flip.iter().enumerate() {
        if flagged {
            surface.reverse_triangle(triangle);
        }
    }
}

fn propagate_orientation(
    mesh: &MeshEditBuffers,
    incidence: &[EdgeIncidence],
    seed: usize,
    visited: &mut [bool],
    flip: &mut [bool],
) {
    let mut queue = VecDeque::from([seed]);
    visited[seed] = true;
    while let Some(triangle) = queue.pop_front() {
        for (edge, forward) in directed_edges(&mesh.indices, triangle) {
            let effective = forward != flip[triangle];
            for &(_, neighbor) in edge_faces(incidence, edge) {
                if visited[neighbor] {
                    continue;
                }
                visited[neighbor] = true;
                // Same effective direction on a shared edge = inconsistent.
                flip[neighbor] = traverses_forward(&mesh.indices, neighbor, edge) == effective;
                queue.push_back(neighbor);
            }
        }
    }
}

fn flip_to_dominant_side(mesh: &MeshEditBuffers, members: &[usize], flip: &mut [bool]) {
    let mut kept_area = 0.0_f64;
    let mut flipped_area = 0.0_f64;
    for &triangle in members {
        let area = triangle_area_f64(mesh, triangle);
        if flip[triangle] {
            flipped_area += area;
        } else {
            kept_area += area;
        }
    }
    if flipped_area > kept_area {
        for &triangle in members {
            flip[triangle] = !flip[triangle];
        }
    }
}

fn closed_component_mask(components: &Components, incidence: &[EdgeIncidence]) -> Vec<bool> {
    let mut closed = vec![true; components.members.len()];
    let mut run_start = 0;
    while run_start < incidence.len() {
        let mut run_end = run_start + 1;
        while run_end < incidence.len() && incidence[run_end].0 == incidence[run_start].0 {
            run_end += 1;
        }
        if run_end - run_start != 2 {
            for &(_, triangle) in &incidence[run_start..run_end] {
                closed[components.component_of[triangle]] = false;
            }
        }
        run_start = run_end;
    }
    closed
}

pub(super) fn six_times_signed_volume(
    mesh: &MeshEditBuffers,
    members: &[usize],
    flip: &[bool],
) -> f64 {
    let Some(&first_triangle) = members.first() else {
        return 0.0;
    };
    let origin = position_f64(mesh, mesh.indices[first_triangle * 3]);
    let mut six_volume = 0.0_f64;
    for &triangle in members {
        let base = triangle * 3;
        let mut second = mesh.indices[base + 1];
        let mut third = mesh.indices[base + 2];
        if flip[triangle] {
            std::mem::swap(&mut second, &mut third);
        }
        let a = position_f64(mesh, mesh.indices[base]) - origin;
        let b = position_f64(mesh, second) - origin;
        let c = position_f64(mesh, third) - origin;
        six_volume += a.dot(b.cross(c));
    }
    six_volume
}

fn directed_edges(indices: &[u32], triangle: usize) -> [((u32, u32), bool); 3] {
    let base = triangle * 3;
    let (a, b, c) = (indices[base], indices[base + 1], indices[base + 2]);
    [
        directed_edge(a, b),
        directed_edge(b, c),
        directed_edge(c, a),
    ]
}

fn directed_edge(from: u32, to: u32) -> ((u32, u32), bool) {
    ((from.min(to), from.max(to)), from < to)
}

fn traverses_forward(indices: &[u32], triangle: usize, edge: (u32, u32)) -> bool {
    directed_edges(indices, triangle)
        .into_iter()
        .find(|&(candidate, _)| candidate == edge)
        .is_some_and(|(_, forward)| forward)
}
