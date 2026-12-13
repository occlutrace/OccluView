//! Pass 7: drop small disconnected components.
//!
//! A component is dropped only when its face count is below
//! `debris_face_fraction` of the largest component's count and its
//! bounding-box diagonal is below `debris_diameter_fraction` of the
//! diagonal over referenced vertices. The largest component is always kept.

use glam::DVec3;

use super::{Components, RepairOptions, RepairReport};
use crate::MeshEditBuffers;

pub(super) fn remove_small_components(
    mesh: &mut MeshEditBuffers,
    components: &Components,
    options: &RepairOptions,
    report: &mut RepairReport,
) {
    if components.members.len() <= 1 {
        return;
    }

    let mut largest = 0;
    for (component, members) in components.members.iter().enumerate().skip(1) {
        if members.len() > components.members[largest].len() {
            largest = component;
        }
    }
    let face_limit =
        f64::from(options.debris_face_fraction) * count_f64(components.members[largest].len());
    let diameter_limit = f64::from(options.debris_diameter_fraction) * referenced_diagonal(mesh);

    let mut discard = vec![false; components.members.len()];
    let mut dropped_any = false;
    for (component, members) in components.members.iter().enumerate() {
        if component == largest {
            continue;
        }
        let small_count = count_f64(members.len()) < face_limit;
        let small_extent = triangles_diagonal(mesh, members) < diameter_limit;
        if small_count && small_extent {
            discard[component] = true;
            dropped_any = true;
            report.removed_debris_components += 1;
            report.removed_debris_triangles += members.len();
        }
    }
    if !dropped_any {
        return;
    }

    let mut kept = Vec::with_capacity(mesh.indices.len());
    for (triangle, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        if !discard[components.component_of[triangle]] {
            kept.extend_from_slice(tri);
        }
    }
    mesh.indices = kept;
}

/// Bounding-box diagonal over the vertices referenced by `triangles`.
fn triangles_diagonal(mesh: &MeshEditBuffers, triangles: &[usize]) -> f64 {
    bbox_diagonal(
        triangles
            .iter()
            .flat_map(|&triangle| &mesh.indices[triangle * 3..triangle * 3 + 3])
            .map(|&index| mesh.vertices[index as usize].position),
    )
}

/// Bounding-box diagonal over every vertex any triangle references.
fn referenced_diagonal(mesh: &MeshEditBuffers) -> f64 {
    bbox_diagonal(
        mesh.indices
            .iter()
            .map(|&index| mesh.vertices[index as usize].position),
    )
}

fn bbox_diagonal(positions: impl Iterator<Item = [f32; 3]>) -> f64 {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    let mut any = false;
    for position in positions {
        let position = DVec3::from_array(position.map(f64::from));
        min = min.min(position);
        max = max.max(position);
        any = true;
    }
    if any {
        (max - min).length()
    } else {
        0.0
    }
}

/// A face count as `f64`: triangle counts stay below 2^53, so the cast is exact.
#[allow(clippy::cast_precision_loss)]
fn count_f64(count: usize) -> f64 {
    count as f64
}
