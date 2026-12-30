//! Shared scan-input helpers: vertex lookup, sampling, bounds, and cancellation control.

use glam::DVec3;

use occluview_geometry::surface::{CancelFlag, GeometryControl, Soup};

pub(crate) fn surface_query_control(cancel: &CancelFlag) -> GeometryControl {
    GeometryControl::cancellable(cancel.clone())
}

pub(crate) fn vertex_at(positions: &[f32], vertex: usize) -> Option<DVec3> {
    let start = vertex.checked_mul(3)?;
    let xyz = positions.get(start..start.checked_add(3)?)?;
    let point = DVec3::new(f64::from(xyz[0]), f64::from(xyz[1]), f64::from(xyz[2]));
    point.is_finite().then_some(point)
}

#[must_use]
pub(crate) fn sample_vertices(soup: Soup<'_>, budget: usize) -> Vec<u32> {
    sample_in_order(soup, budget, 0..soup.vertex_count())
}

/// The sample an unwelded soup of the same triangles gives: every corner counts, not every
/// vertex.
#[must_use]
pub(crate) fn sample_corners(soup: Soup<'_>, budget: usize) -> Vec<u32> {
    sample_in_order(
        soup,
        budget,
        soup.indices.iter().map(|&vertex| vertex as usize),
    )
}

fn sample_in_order(
    soup: Soup<'_>,
    budget: usize,
    order: impl Iterator<Item = usize> + Clone,
) -> Vec<u32> {
    let count = soup.vertex_count();
    if count == 0 || budget == 0 {
        return Vec::new();
    }
    let usable = order
        .clone()
        .filter(|&vertex| !soup.is_excluded(vertex) && vertex_at(soup.positions, vertex).is_some())
        .count();
    if usable == 0 {
        return Vec::new();
    }
    let stride = usable.div_ceil(budget).max(1);
    let mut out = Vec::with_capacity(usable.div_ceil(stride));
    let mut usable_seen = 0usize;
    for vertex in order {
        if soup.is_excluded(vertex) || vertex_at(soup.positions, vertex).is_none() {
            continue;
        }
        if usable_seen.is_multiple_of(stride)
            && let Ok(index) = u32::try_from(vertex)
        {
            out.push(index);
        }
        usable_seen += 1;
    }
    out
}

/// Bounding-box center and diagonal (mm) over included finite vertices; `None` if none qualify.
#[must_use]
pub fn bounds_of(soup: Soup<'_>) -> Option<(DVec3, f64)> {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    let mut seen = false;
    for vertex in 0..soup.vertex_count() {
        if !soup.is_excluded(vertex)
            && let Some(point) = vertex_at(soup.positions, vertex)
        {
            min = min.min(point);
            max = max.max(point);
            seen = true;
        }
    }
    seen.then(|| ((min + max) * 0.5, (max - min).length()))
}

#[cfg(test)]
mod tests;
