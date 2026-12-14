//! Collapsing penetration patches to one depth: vertices deeper than the epsilon are
//! chained by Euclidean distance within [`FLATTEN_CHAIN_RADIUS_MM`], ignoring topology.

use glam::DVec3;

use crate::components::connected_components;

/// Chaining radius for per-patch flattening, in millimeters.
const FLATTEN_CHAIN_RADIUS_MM: f64 = 0.75;

/// Collapses every connected penetration patch to its peak depth; fewer than two penetrating
/// vertices or invalid input leaves `signed_mm` untouched.
pub(crate) fn flatten_penetration_patches(positions: &[f32], signed_mm: &mut [f32]) {
    let mut penetrating: Vec<usize> = Vec::new();
    for (index, value) in signed_mm.iter().enumerate() {
        if value.is_finite() && *value < -super::PENETRATION_EPS_MM {
            penetrating.push(index);
        }
    }
    if penetrating.len() < 2 {
        return;
    }

    let Some(points) = collect_member_points(positions, &penetrating) else {
        return;
    };
    let (labels, patch_count) = connected_components(&points, FLATTEN_CHAIN_RADIUS_MM);

    let mut deepest_mm = vec![f32::INFINITY; patch_count];
    for (slot, vertex) in penetrating.iter().enumerate() {
        let Some(label) = labels.get(slot) else {
            continue;
        };
        let Some(value) = signed_mm.get(*vertex) else {
            continue;
        };
        if let Some(deepest_mm) = deepest_mm.get_mut(*label) {
            if *value < *deepest_mm {
                *deepest_mm = *value;
            }
        }
    }
    for (slot, vertex) in penetrating.iter().enumerate() {
        let Some(label) = labels.get(slot) else {
            continue;
        };
        let Some(deepest_mm) = deepest_mm.get(*label) else {
            continue;
        };
        if let Some(value) = signed_mm.get_mut(*vertex) {
            *value = *deepest_mm;
        }
    }
}

/// Vertex positions for `penetrating`, or `None` on an out-of-range index or non-finite position.
fn collect_member_points(positions: &[f32], penetrating: &[usize]) -> Option<Vec<DVec3>> {
    let mut points = Vec::with_capacity(penetrating.len());
    for vertex in penetrating {
        let offset = vertex.checked_mul(3)?;
        let point = DVec3::new(
            f64::from(*positions.get(offset)?),
            f64::from(*positions.get(offset + 1)?),
            f64::from(*positions.get(offset + 2)?),
        );
        if !point.is_finite() {
            return None;
        }
        points.push(point);
    }
    Some(points)
}
