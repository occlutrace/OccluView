//! Corner-weighted contact area, clusters, and deepest penetration; the X split uses the finite-vertex mean.

use glam::DVec3;

use crate::components::connected_components;
use crate::narrow::to_u32;
use crate::NO_CONTACT_MM;

/// A finite corner value at or below this counts as touching, in millimeters.
const TOUCH_MM: f32 = 0.02;

/// Radius within which touching-triangle centroids join one contact cluster, in millimeters; clustering ignores mesh topology.
const CONTACT_CLUSTER_RADIUS_MM: f64 = 3.0;

/// What one contact reading counted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactStats {
    /// Approximate corner-weighted contact area on the subject, in square millimeters. Each triangle contributes its area times the share of its corners at or below the touch tolerance.
    pub contact_area_mm2: f64,
    /// Clusters of touching-triangle centroids.
    pub contacts: u32,
    /// Deepest normal-projected penetration, in millimeters; 0 when no vertex penetrates.
    pub deepest_mm: f64,
    /// Touching area whose centroid X lies below the finite-vertex mean, in square millimeters.
    pub minus_x_area_mm2: f64,
    /// Touching area whose centroid X lies at or above the finite-vertex mean, in square millimeters.
    pub plus_x_area_mm2: f64,
}

/// Contact statistics for the subject surface; `values` holds one signed millimeter entry per whole xyz triple in `positions`. A shape mismatch,
/// fewer than three vertices, or fewer than one triangle returns the default; non-finite positions are excluded from the X mean and skip their triangles, as do missing or out-of-range corner indices.
pub(crate) fn compute_contact_stats(
    positions: &[f32],
    indices: &[u32],
    values: &[f32],
) -> ContactStats {
    let vertex_count = positions.len() / 3;
    if vertex_count < 3 || values.len() != vertex_count || indices.len() < 3 {
        return ContactStats::default();
    }
    let mut total_x = 0.0_f64;
    let mut finite_vertex_count = 0usize;
    for vertex in 0..vertex_count {
        let offset = vertex * 3;
        let point = DVec3::new(
            f64::from(positions[offset]),
            f64::from(positions[offset + 1]),
            f64::from(positions[offset + 2]),
        );
        if point.is_finite() {
            total_x += point.x;
            finite_vertex_count += 1;
        }
    }
    let mean_x = if finite_vertex_count == 0 {
        0.0
    } else {
        total_x / to_f64(finite_vertex_count)
    };

    let mut stats = ContactStats::default();
    let mut contact_centroids: Vec<DVec3> = Vec::new();
    for triangle in indices.as_chunks::<3>().0 {
        let Some(first) = corner_sample(positions, triangle[0], values) else {
            continue;
        };
        let Some(second) = corner_sample(positions, triangle[1], values) else {
            continue;
        };
        let Some(third) = corner_sample(positions, triangle[2], values) else {
            continue;
        };
        let touching = [first.1, second.1, third.1]
            .iter()
            .filter(|value| is_touching(**value))
            .count();
        if touching == 0 {
            continue;
        }
        let area = triangle_area(first.0, second.0, third.0);
        let contribution = area * (to_f64(touching) / 3.0);
        stats.contact_area_mm2 += contribution;
        let centroid = (first.0 + second.0 + third.0) / 3.0;
        if centroid.x < mean_x {
            stats.minus_x_area_mm2 += contribution;
        } else {
            stats.plus_x_area_mm2 += contribution;
        }
        contact_centroids.push(centroid);
    }

    stats.deepest_mm = deepest_penetration(values);
    stats.contacts = to_u32(connected_components(&contact_centroids, CONTACT_CLUSTER_RADIUS_MM).1);
    stats
}

fn corner_sample(positions: &[f32], index: u32, values: &[f32]) -> Option<(DVec3, f32)> {
    let vertex = usize::try_from(index).ok()?;
    let offset = vertex.checked_mul(3)?;
    let point = DVec3::new(
        f64::from(*positions.get(offset)?),
        f64::from(*positions.get(offset + 1)?),
        f64::from(*positions.get(offset + 2)?),
    );
    let value = *values.get(vertex)?;
    point.is_finite().then_some((point, value))
}

fn is_touching(value: f32) -> bool {
    value != NO_CONTACT_MM && value.is_finite() && value <= TOUCH_MM
}

fn triangle_area(first: DVec3, second: DVec3, third: DVec3) -> f64 {
    let cross = (second - first).cross(third - first);
    let doubled = cross.length();
    if doubled.is_finite() {
        0.5 * doubled
    } else {
        0.0
    }
}

fn deepest_penetration(values: &[f32]) -> f64 {
    let mut deepest = 0.0_f64;
    for value in values {
        if !value.is_finite() || *value >= 0.0 {
            continue;
        }
        deepest = deepest.max(-f64::from(*value));
    }
    deepest
}

#[allow(clippy::cast_precision_loss)]
fn to_f64(value: usize) -> f64 {
    value as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_mismatch_returns_the_default() {
        let positions = [0.0; 9];
        let indices = [0, 1, 2];
        assert_eq!(
            compute_contact_stats(&positions, &indices, &[0.0; 2]),
            ContactStats::default()
        );
        assert_eq!(
            compute_contact_stats(&positions, &[0, 1], &[0.0; 3]),
            ContactStats::default()
        );
        assert_eq!(
            compute_contact_stats(&[0.0; 8], &indices, &[0.0; 3]),
            ContactStats::default()
        );
    }
}
