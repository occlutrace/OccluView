//! Collapsing penetration patches to one depth, chained by distance within [`FLATTEN_CHAIN_RADIUS_MM`].

use glam::DVec3;

use crate::components::connected_components;

/// Distance at which two penetrating vertices join one patch, in millimeters; connectivity ignores mesh topology.
const FLATTEN_CHAIN_RADIUS_MM: f64 = 0.75;

/// Collapse each connected penetration patch to its deepest value; entries not deeper than the penetration epsilon and the whole slice when fewer than two penetrate or a position is unusable stay unchanged.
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
