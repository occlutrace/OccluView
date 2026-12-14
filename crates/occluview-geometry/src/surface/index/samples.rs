//! Deterministic sampling over an index: area-weighted feature-cloud points and
//! component-spread triangle representatives.
//!
//! Feature-cloud voxels are keyed by [`FEATURE_VOXEL_MM`] and visited in key order;
//! representative samples are chosen by a fixed stride over components and slots.

use std::collections::BTreeMap;

use glam::DVec3;

use crate::surface::control::GeometryStop;
use super::SurfaceIndex;

/// One triangle representative: centroid in the query frame, stored unit facet
/// normal and connected-component index.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct SurfaceSample {
    pub point: DVec3,
    pub normal: DVec3,
    pub component: usize,
}

/// One feature-cloud sample: mean position of the samples in one voxel and their
/// normalized summed facet normal.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct FeaturePoint {
    pub position: DVec3,
    pub normal: DVec3,
}

/// Edge length of one feature-cloud voxel in millimeters.
#[doc(hidden)]
pub const FEATURE_VOXEL_MM: f64 = 0.7;

/// Voxel key for the feature grid; a non-finite or huge coordinate yields `None`.
#[doc(hidden)]
#[allow(clippy::cast_possible_truncation)]
pub fn feature_voxel_key(point: DVec3) -> Option<(i32, i32, i32)> {
    let coordinate = |value: f64| {
        let scaled = (value / FEATURE_VOXEL_MM).floor();
        (scaled.is_finite() && scaled.abs() < 1_000_000.0).then_some(scaled as i32)
    };
    Some((
        coordinate(point.x)?,
        coordinate(point.y)?,
        coordinate(point.z)?,
    ))
}

/// Digit-reversed fraction of `index` in `base`, the Halton sequence that places
/// feature-cloud samples; tests reuse it to place probe points.
#[allow(clippy::cast_precision_loss)]
pub(super) fn radical_inverse(mut index: usize, base: usize) -> f64 {
    let mut result = 0.0;
    let mut scale = 1.0 / base as f64;
    while index > 0 {
        result += (index % base) as f64 * scale;
        index /= base;
        scale /= base as f64;
    }
    result
}

impl SurfaceIndex {
    /// Deterministic area samples aggregated into 0.7 mm voxels, at most 4096; empty
    /// below 10,000 triangles, on an allocation or charge failure, or when the sampled
    /// area is not positive and finite or a sample falls outside the feature voxel range.
    #[allow(clippy::cast_precision_loss)]
    #[doc(hidden)]
    pub fn feature_cloud(&self) -> Vec<FeaturePoint> {
        const SAMPLE_COUNT: usize = 30_000;
        if self.corners.len() < 10_000 {
            return Vec::new();
        }
        let mut areas = Vec::new();
        if areas.try_reserve_exact(self.corners.len()).is_err() {
            if let Some(control) = &self.query_control {
                control.stop(GeometryStop::ResourceLimit);
            }
            return Vec::new();
        }
        let mut total = 0.;
        for triangle in &self.corners {
            if self
                .query_control
                .as_ref()
                .is_some_and(|c| c.charge_operations(1).is_err())
            {
                return Vec::new();
            }
            let area = (triangle[1] - triangle[0])
                .cross(triangle[2] - triangle[0])
                .length()
                * 0.5;
            areas.push(area);
            total += area;
        }
        if !total.is_finite() || total <= 0.0 {
            return Vec::new();
        }
        let mut cells: BTreeMap<(i32, i32, i32), (DVec3, DVec3, u32)> = BTreeMap::new();
        let mut triangle_slot = 0;
        let mut preceding_area = 0.0;
        for sample_slot in 0..SAMPLE_COUNT {
            if self
                .query_control
                .as_ref()
                .is_some_and(|c| c.charge_operations(1).is_err())
            {
                return Vec::new();
            }
            let target = (sample_slot as f64 + 0.5) * total / SAMPLE_COUNT as f64;
            while triangle_slot + 1 < areas.len() && preceding_area + areas[triangle_slot] < target
            {
                if self
                    .query_control
                    .as_ref()
                    .is_some_and(|c| c.charge_operations(1).is_err())
                {
                    return Vec::new();
                }
                preceding_area += areas[triangle_slot];
                triangle_slot += 1;
            }
            let triangle = self.corners[triangle_slot];
            let bary_u = radical_inverse(sample_slot + 1, 2).sqrt();
            let bary_v = radical_inverse(sample_slot + 1, 3);
            let point = triangle[0] * (1.0 - bary_u)
                + triangle[1] * (bary_u * (1.0 - bary_v))
                + triangle[2] * (bary_u * bary_v);
            let Some(key) = feature_voxel_key(point) else {
                return Vec::new();
            };
            let entry = cells.entry(key).or_insert((DVec3::ZERO, DVec3::ZERO, 0));
            entry.0 += point;
            entry.1 += self.normals[triangle_slot];
            entry.2 += 1;
        }
        let stride = cells.len().div_ceil(4096).max(1);
        cells
            .into_values()
            .enumerate()
            .filter(|(ordinal, _)| ordinal.is_multiple_of(stride))
            .map(|(_, entry)| entry)
            .filter_map(|(point, normal, count)| {
                let normal = normal.normalize_or_zero();
                (count > 0 && normal.length_squared() > 0.0).then_some(FeaturePoint {
                    position: point / f64::from(count),
                    normal,
                })
            })
            .collect()
    }

    /// At most `budget` samples, seeded from evenly spaced components before striding
    /// over triangle slots; ordered by slot. A zero budget returns none.
    #[must_use]
    #[doc(hidden)]
    pub fn representative_samples(&self, budget: usize) -> Vec<SurfaceSample> {
        if budget == 0 || self.corners.is_empty() {
            return Vec::new();
        }
        let target = budget.min(self.corners.len());
        let mut selected = vec![false; self.corners.len()];
        let mut slots = Vec::with_capacity(target);

        // Seed up to `target` components at an even stride in the component list, so a
        // dense component cannot take the whole budget.
        let component_slots = target.min(self.components.len());
        let mut first_component_slots = vec![None; self.components.len()];
        for (slot, &component) in self.triangle_components.iter().enumerate() {
            if let Some(first) = first_component_slots.get_mut(component) {
                *first = (*first).or(Some(slot));
            }
        }
        for rank in 0..component_slots {
            let component = rank * self.components.len() / component_slots;
            if let Some(Some(slot)) = first_component_slots.get(component).copied() {
                selected[slot] = true;
                slots.push(slot);
            }
        }

        let stride = self.corners.len().div_ceil(target).max(1);
        for slot in (0..self.corners.len()).step_by(stride) {
            if slots.len() == target {
                break;
            }
            if !selected[slot] {
                selected[slot] = true;
                slots.push(slot);
            }
        }
        if slots.len() < target {
            for (slot, is_selected) in selected.iter_mut().enumerate() {
                if slots.len() == target {
                    break;
                }
                if !*is_selected {
                    *is_selected = true;
                    slots.push(slot);
                }
            }
        }
        slots.sort_unstable();
        slots
            .into_iter()
            .filter_map(|slot| {
                let corners = self.corners.get(slot)?;
                let normal = *self.normals.get(slot)?;
                let component = *self.triangle_components.get(slot)?;
                Some(SurfaceSample {
                    point: (corners[0] + corners[1] + corners[2]) / 3.0,
                    normal,
                    component,
                })
            })
            .collect()
    }
}
