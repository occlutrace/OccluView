//! Shared scan-input helpers: finite vertex lookup, evenly spaced vertex
//! sampling, bounding box and diagonal, and a cancellation-only geometry control.

use glam::DVec3;

use occluview_geometry::surface::{CancelFlag, GeometryControl, Soup};

/// Geometry control bounded only by the shared `cancel` flag.
pub(crate) fn surface_query_control(cancel: &CancelFlag) -> GeometryControl {
    GeometryControl::cancellable(cancel.clone())
}

/// Finite xyz triple at `vertex`; `None` on out-of-range, overflowing, or non-finite input.
pub(crate) fn vertex_at(positions: &[f32], vertex: usize) -> Option<DVec3> {
    let start = vertex.checked_mul(3)?;
    let xyz = positions.get(start..start.checked_add(3)?)?;
    let point = DVec3::new(f64::from(xyz[0]), f64::from(xyz[1]), f64::from(xyz[2]));
    point.is_finite().then_some(point)
}

/// Up to `budget` usable vertex indices, evenly spaced; empty when `budget` is zero or none usable.
#[must_use]
pub(crate) fn sample_vertices(soup: Soup<'_>, budget: usize) -> Vec<u32> {
    let count = soup.vertex_count();
    if count == 0 || budget == 0 {
        return Vec::new();
    }
    let usable = (0..count)
        .filter(|&vertex| !soup.is_excluded(vertex) && vertex_at(soup.positions, vertex).is_some())
        .count();
    if usable == 0 {
        return Vec::new();
    }
    let stride = usable.div_ceil(budget).max(1);
    let mut out = Vec::with_capacity(usable.div_ceil(stride));
    let mut usable_seen = 0usize;
    for vertex in 0..count {
        if soup.is_excluded(vertex) || vertex_at(soup.positions, vertex).is_none() {
            continue;
        }
        if usable_seen.is_multiple_of(stride) {
            if let Ok(index) = u32::try_from(vertex) {
                out.push(index);
            }
        }
        usable_seen += 1;
    }
    out
}

/// Bounding-box center and diagonal (mm) in the soup's frame over included
/// finite vertices; `None` when no vertex qualifies.
#[must_use]
pub fn bounds_of(soup: Soup<'_>) -> Option<(DVec3, f64)> {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    let mut seen = false;
    for vertex in 0..soup.vertex_count() {
        if !soup.is_excluded(vertex) {
            if let Some(point) = vertex_at(soup.positions, vertex) {
                min = min.min(point);
                max = max.max(point);
                seen = true;
            }
        }
    }
    seen.then(|| ((min + max) * 0.5, (max - min).length()))
}

#[cfg(test)]
#[path = "sample_tests.rs"]
mod tests;
