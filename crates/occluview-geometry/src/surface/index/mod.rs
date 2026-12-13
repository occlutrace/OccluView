//! Nearest-surface queries over a triangle soup.
//!
//! A grid plus a coarse occupancy map answers exact nearest points and
//! source-id tie-breaks as a full scan would. Normals come from triangle
//! winding mapped by the query frame. Facet boxes are built once; a previous
//! facet is reused only as a recomputed upper bound.

use std::collections::BTreeMap;
use std::ops::Range;

use glam::{DAffine3, DMat3, DVec3};

use crate::{closest_feature_on_triangle, ClosestTriangleFeature};
use super::grid::{block_count, cell_count, flat_index, grid_dims, sweep};
use super::surface_topology::Topology;
use super::{BuildOutcome, GeometryControl, GeometryMemory, GeometryStop, QueryOutcome, Soup};

mod build;

/// Triangles with doubled query-frame area at or below this are dropped.
const MIN_DOUBLE_AREA: f64 = 1e-12;

/// Cell size as a multiple of the mean longest triangle edge.
const CELL_EDGE_FACTOR: f64 = 2.0;

/// Upper bound on total grid cells; the cell grows until the count fits.
const MAX_CELLS: usize = 4_000_000;

/// Fine cells per coarse block along each axis.
pub(super) const COARSE_BLOCK: i64 = 4;

/// Running answer during one query; distances are squared.
#[derive(Clone, Copy)]
struct Candidate {
    distance_sq: f64,
    source: u32,
    point: DVec3,
    slot: usize,
    feature: ClosestTriangleFeature,
}

/// Shared accounting and upper bound throughout one nested traversal.
struct Traversal<'a> {
    best: Option<Candidate>,
    tests: u64,
    control: &'a GeometryControl,
    // A triangle repeats work in every overlapping bucket; the cache drops it
    // without changing pruning or ties.
    tested: &'a mut [u64; 1024],
    generation: u32,
    hint: Option<(usize, [DVec3; 3])>,
}

impl Traversal<'_> {
    fn seen_or_mark(&mut self, slot: u32, triangles: usize) -> bool {
        // Small indexes map directly; larger ones spread adjacent facets, so a
        // collision only repeats work.
        let cache_slot = if triangles <= self.tested.len() {
            slot as usize
        } else {
            (slot.wrapping_mul(0x9e37_79b9) >> 22) as usize
        };
        let tag = (u64::from(self.generation) << 32) | u64::from(slot);
        let seen = self.tested[cache_slot] == tag;
        self.tested[cache_slot] = tag;
        seen
    }
}

/// Facet upper bound from a previous query of the same sample, used only as a
/// recomputed bound.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceQueryHint {
    facet_slot_and_corners: (usize, [DVec3; 3]),
}

/// Reusable bounded scratch for a serial sequence of exact queries.
/// The preceding facet is kept only as a recomputed upper bound.
pub struct SurfaceQueryScratch {
    tested: [u64; 1024],
    generation: u32,
    hint: Option<(usize, [DVec3; 3])>,
    control: GeometryControl,
    _memory: GeometryMemory,
}

impl SurfaceQueryScratch {
    /// Reserve the scratch once and release it on drop.
    ///
    /// # Errors
    /// Returns cancellation, deadline or allocation admission exhaustion.
    pub fn new(control: &GeometryControl) -> Result<Self, GeometryStop> {
        let memory = control.reserve(size_of::<Self>())?;
        Ok(Self {
            tested: [0; 1024],
            generation: 0,
            hint: None,
            control: control.clone(),
            _memory: memory,
        })
    }

    /// The preceding query's facet as a recomputable upper bound.
    pub fn facet_hint(&self) -> Option<SurfaceQueryHint> {
        self.hint.map(|facet| SurfaceQueryHint { facet_slot_and_corners: facet })
    }

    /// Prefer `hint` for the next query; `None` keeps the preceding hint.
    pub fn set_facet_hint(&mut self, hint: Option<SurfaceQueryHint>) {
        if let Some(hint) = hint {
            self.hint = Some(hint.facet_slot_and_corners);
        }
    }

    fn begin(&mut self) -> Result<(), GeometryStop> {
        if let Some(stop) = self.control.checkpoint() {
            return Err(stop);
        }
        if self.generation == u32::MAX {
            for chunk in self.tested.chunks_mut(128) {
                self.control.charge_operations(chunk.len() as u64)?;
                chunk.fill(0);
            }
            self.generation = 0;
        }
        self.generation += 1;
        Ok(())
    }
}

/// One query's fixed terms: the point, the squared radius and the allowed cell
/// window.
struct QueryWindow {
    point: DVec3,
    limit_sq: f64,
    home: [i64; 3],
    low: [i64; 3],
    high: [i64; 3],
}

impl QueryWindow {
    fn rings(&self) -> i64 {
        let mut rings = 0;
        for axis in 0..3 {
            rings = rings
                .max(self.home[axis] - self.low[axis])
                .max(self.high[axis] - self.home[axis]);
        }
        rings
    }
}

/// The nearest point found on a surface, with the geometry that produced it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceHit {
    /// The closest point on the surface, in the surface's own frame.
    pub point: DVec3,
    /// Unit local-winding normal mapped by the authored inverse transpose; a
    /// singular frame falls back to the triangle cross product.
    pub normal: DVec3,
    /// Index of that triangle within the source soup.
    pub triangle: u32,
    /// Unit outward normal of the closest feature; `(query - point) · pseudo_normal`
    /// gives the side of the surface.
    pub pseudo_normal: DVec3,
    /// Closest feature lies on an open border, including a masked rim.
    pub on_border: bool,
}

/// A deterministic triangle representative for bounded overlap checks.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct SurfaceSample {
    /// Triangle centroid in the index's own frame.
    pub point: DVec3,
    /// The triangle's normal in the index frame.
    pub normal: DVec3,
    pub component: usize,
}

/// One roughly uniform surface representative for global shape matching.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct FeaturePoint {
    /// Representative position in the index's frame.
    pub position: DVec3,
    /// Mean mapped normal of the sampled triangles.
    pub normal: DVec3,
}

#[doc(hidden)]
/// Grid size in millimetres for deduplicating sampled surface features.
pub const FEATURE_VOXEL_MM: f64 = 0.7;

/// Voxel coordinates for the feature grid; a non-finite or huge coordinate
/// yields `None`.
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

fn bounded_grid(extent: DVec3, mean_edge: f64) -> (f64, [i64; 3]) {
    let diagonal = extent.length().max(1e-3);
    let mut cell = (mean_edge * CELL_EDGE_FACTOR).clamp(1e-3, diagonal);
    let mut dims = grid_dims(extent, cell);
    while cell_count(dims) > MAX_CELLS {
        cell *= 2.0;
        dims = grid_dims(extent, cell);
    }
    (cell, dims)
}

/// Van der Corput sequence value in [0, 1) for `index` in `base`.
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

/// A spatial index answering "what is the closest surface point to this?".
#[derive(Debug)]
pub struct SurfaceIndex {
    corners: Vec<[DVec3; 3]>,
    facet_bounds: Vec<(DVec3, DVec3)>,
    normals: Vec<DVec3>,
    sources: Vec<u32>,
    min: DVec3,
    max: DVec3,
    cell: f64,
    dims: [i64; 3],
    starts: Vec<u32>,
    items: Vec<u32>,
    blocks: [i64; 3],
    gaps: Vec<u8>,
    components: Vec<(DVec3, DVec3)>,
    triangle_components: Vec<usize>,
    topology: Topology,
    surface_area_mm2: f64,
    memory: Vec<GeometryMemory>,
    query_control: Option<GeometryControl>,
    default_control: GeometryControl,
    normal_frame_valid: bool,
}

impl SurfaceIndex {
    /// Build an index over every usable triangle in `soup`; degenerate and
    /// excluded geometry is omitted. Returns `None` when nothing usable
    /// survives or the build ends partial.
    #[must_use]
    pub fn build(soup: Soup<'_>) -> Option<Self> {
        match Self::build_controlled(soup, DAffine3::IDENTITY, &GeometryControl::unlimited()) {
            BuildOutcome::Complete(index) => Some(index),
            BuildOutcome::Partial { .. } | BuildOutcome::Empty => None,
        }
    }

    /// Build in a private f64 query frame without baking f32 vertices.
    /// Overflow and interruption produce a partial outcome, never a prefix index.
    pub fn build_controlled(
        soup: Soup<'_>,
        local_to_query: DAffine3,
        control: &GeometryControl,
    ) -> BuildOutcome<Self> {
        match Self::try_build(soup, local_to_query, control) {
            Ok(Some(index)) => BuildOutcome::Complete(index),
            Ok(None) => BuildOutcome::Empty,
            Err(reason) => BuildOutcome::Partial {
                value: None,
                reason,
            },
        }
    }

    /// Attach a control to [`Self::nearest`]; interrupted answers become `None`.
    pub fn set_query_control(&mut self, control: GeometryControl) {
        self.query_control = Some(control);
    }

    /// Conservative resident bytes for admitting a borrowed cached index,
    /// excluding mesh buffers.
    pub fn resident_size_bytes(&self) -> u64 {
        self.memory.iter().fold(0u64, |sum, allocation| {
            sum.saturating_add(allocation.bytes())
        })
    }

    /// The control that bounds [`Self::nearest`], if one is attached.
    pub fn query_control(&self) -> Option<&GeometryControl> {
        self.query_control.as_ref()
    }

    /// Source triangles in stable source order; points are already f64 query coordinates.
    pub fn triangles(&self) -> impl Iterator<Item = (u32, [DVec3; 3], DVec3)> + '_ {
        self.sources
            .iter()
            .copied()
            .zip(self.corners.iter().copied())
            .zip(self.normals.iter().copied())
            .map(|((source, points), normal)| (source, points, normal))
    }

    /// Whether directed shared edges have consistent winding and manifold
    /// incidence. Also false when the query frame is singular or non-finite.
    pub fn orientation_coherent(&self) -> bool {
        self.topology.orientation_coherent && self.normal_frame_valid
    }

    /// Grid cell size in query-frame units, derived from the mean triangle edge.
    #[must_use]
    pub fn cell_size(&self) -> f64 {
        self.cell
    }

    /// Number of triangles the index actually kept.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.corners.len()
    }

    /// Total area of the indexed surface in query-frame square units.
    #[must_use]
    pub fn surface_area_mm2(&self) -> f64 {
        self.surface_area_mm2
    }

    /// The axis-aligned bounds of the indexed surface in its own frame.
    #[must_use]
    pub fn bounds(&self) -> (DVec3, DVec3) {
        (self.min, self.max)
    }

    /// Bounds per connected component, ordered by ascending root vertex id; used
    /// as bounded coarse hypotheses during alignment.
    #[must_use]
    pub fn component_bounds(&self) -> &[(DVec3, DVec3)] {
        &self.components
    }

    /// Deterministic area samples aggregated by 0.7 mm voxel, at most 4096 voxels.
    /// Empty below 10,000 triangles and on any charge or allocation failure; only
    /// the scan is charged.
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

    /// At most `budget` deterministic triangle representatives for an independent
    /// overlap signal; nearest queries use the complete surface.
    #[must_use]
    #[doc(hidden)]
    pub fn representative_samples(&self, budget: usize) -> Vec<SurfaceSample> {
        if budget == 0 || self.corners.is_empty() {
            return Vec::new();
        }
        let target = budget.min(self.corners.len());
        let mut selected = vec![false; self.corners.len()];
        let mut slots = Vec::with_capacity(target);

        // Give each component a representative first so one dense component
        // cannot take the whole budget.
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

    /// Closest surface point within `radius`, or `None` when nothing is in reach.
    /// Ties break on the lower source triangle index; interrupted queries return
    /// `None`, while the controlled variants report a best-so-far hit.
    #[must_use]
    pub fn nearest(&self, point: DVec3, radius: f64) -> Option<SurfaceHit> {
        let control = self.query_control.as_ref().unwrap_or(&self.default_control);
        match self.nearest_controlled(point, radius, control) {
            QueryOutcome::Complete(hit) => hit,
            QueryOutcome::Interrupted { .. } => None,
        }
    }

    /// Exact nearest answer, or an explicit interrupted best-so-far. Invalid point
    /// or radius yields exact absence; an interrupted traversal is never reported
    /// as absence.
    pub fn nearest_controlled(
        &self,
        point: DVec3,
        radius: f64,
        control: &GeometryControl,
    ) -> QueryOutcome<SurfaceHit> {
        let mut scratch = match SurfaceQueryScratch::new(control) {
            Ok(scratch) => scratch,
            Err(reason) => return QueryOutcome::Interrupted { best: None, reason },
        };
        self.nearest_with_scratch(point, radius, &mut scratch)
    }

    /// Exact query using already admitted serial scratch, with the same contract
    /// as [`Self::nearest_controlled`].
    pub fn nearest_with_scratch(
        &self,
        point: DVec3,
        radius: f64,
        scratch: &mut SurfaceQueryScratch,
    ) -> QueryOutcome<SurfaceHit> {
        if let Err(reason) = scratch.begin() {
            return QueryOutcome::Interrupted { best: None, reason };
        }
        let mut traversal = Traversal {
            best: None,
            tests: 0,
            control: &scratch.control,
            tested: &mut scratch.tested,
            generation: scratch.generation,
            hint: scratch.hint,
        };
        let outcome = self.query(point, radius, &mut traversal);
        let hit = traversal
            .best
            .map(|found: Candidate| self.surface_hit(found.slot, found.source, found.point, found.feature));
        scratch.hint = traversal.best.and_then(|found| {
            self.corners
                .get(found.slot)
                .copied()
                .map(|corners| (found.slot, corners))
        });
        match outcome {
            Ok(()) => QueryOutcome::Complete(hit),
            Err(reason) => {
                if self.query_control.is_some() {
                    scratch.control.stop(reason);
                }
                QueryOutcome::Interrupted { best: hit, reason }
            }
        }
    }

    fn query(
        &self,
        point: DVec3,
        radius: f64,
        traversal: &mut Traversal<'_>,
    ) -> Result<(), GeometryStop> {
        traversal.control.begin_query()?;
        if !point.is_finite() || !radius.is_finite() || radius <= 0.0 {
            return Ok(());
        }
        // A point farther from the mesh box than the radius cannot reach a triangle.
        if (point.clamp(self.min, self.max) - point).length_squared() > radius * radius {
            return Ok(());
        }
        // A point on the hint facet bounds the nearest distance from above;
        // matching corners make reuse safe.
        if let Some((slot, corners)) = traversal.hint {
            if self.corners.get(slot) == Some(&corners) {
                traversal.control.triangle_test(&mut traversal.tests)?;
                let (candidate, feature) =
                    closest_feature_on_triangle(point, corners[0], corners[1], corners[2]);
                let distance = (candidate - point).length_squared();
                if !distance.is_finite() || !candidate.is_finite() {
                    return Err(GeometryStop::Numerical);
                }
                let slot_id = u32::try_from(slot).map_err(|_| GeometryStop::Numerical)?;
                traversal.seen_or_mark(slot_id, self.corners.len());
                if distance <= radius * radius {
                    traversal.best = Some(Candidate {
                        distance_sq: distance,
                        source: self.sources.get(slot).copied().unwrap_or(u32::MAX),
                        point: candidate,
                        slot,
                        feature,
                    });
                }
            }
        }
        let bounded_radius = traversal.best.map_or(radius, |found| {
            (found.distance_sq + 32. * f64::EPSILON * found.distance_sq.max(1.))
                .sqrt()
                .min(radius)
        });
        let reach = DVec3::splat(bounded_radius);
        let query = QueryWindow {
            point,
            limit_sq: radius * radius,
            home: self.cell_of(point),
            low: self.cell_of(point - reach),
            high: self.cell_of(point + reach),
        };

        // Shells the coarse level proved empty are not walked.
        for ring in self.first_ring(query.home)..=query.rings() {
            // Skip a shell only when its floor exceeds the best distance; an equal
            // distance may still win on source index.
            traversal.control.charge_operations(1)?;
            let ceiling = traversal.best.map_or(query.limit_sq, |found| found.distance_sq);
            if self.ring_floor(&query, ring) > ceiling {
                break;
            }
            self.visit_ring(&query, ring, traversal)?;
        }

        Ok(())
    }

    fn surface_hit(
        &self,
        slot: usize,
        source: u32,
        point: DVec3,
        feature: ClosestTriangleFeature,
    ) -> SurfaceHit {
        let normal = self.normals.get(slot).copied().unwrap_or(DVec3::Z);
        let (pseudo_normal, on_border) = self.topology.feature_normal(slot, feature, normal);
        SurfaceHit {
            point,
            normal,
            triangle: source,
            pseudo_normal,
            on_border,
        }
    }

    /// Lower bound on squared distance to any cell of shell `ring`; infinity when
    /// the shell holds no cell in the window.
    #[allow(clippy::cast_precision_loss)]
    fn ring_floor(&self, query: &QueryWindow, ring: i64) -> f64 {
        let point = query.point.to_array();
        let origin = self.min.to_array();
        let mut gap = f64::INFINITY;
        for axis in 0..3 {
            let home = query.home[axis];
            if home + ring <= query.high[axis] {
                let plane = origin[axis] + (home + ring) as f64 * self.cell;
                gap = gap.min((plane - point[axis]).max(0.0));
            }
            if home - ring >= query.low[axis] {
                let plane = origin[axis] + (home - ring + 1) as f64 * self.cell;
                gap = gap.min((point[axis] - plane).max(0.0));
            }
        }
        if gap.is_finite() {
            gap * gap
        } else {
            f64::INFINITY
        }
    }

    /// Visit every cell of shell `ring` inside the query window. A shell is a cube
    /// surface: full x-runs on the near and far z planes, end columns between.
    fn visit_ring(
        &self,
        query: &QueryWindow,
        ring: i64,
        traversal: &mut Traversal<'_>,
    ) -> Result<(), GeometryStop> {
        let (home, low, high) = (query.home, query.low, query.high);
        let span = |axis: usize| {
            (home[axis].saturating_sub(ring).max(low[axis]))
                ..=(home[axis].saturating_add(ring).min(high[axis]))
        };
        let columns = span(0);
        let run = columns.end() - columns.start() + 1;
        for z in span(2) {
            traversal.control.charge_operations(1)?;
            let z_edge = (z - home[2]).abs() == ring;
            for y in span(1) {
                traversal.control.charge_operations(1)?;
                if z_edge || (y - home[1]).abs() == ring {
                    self.visit_run(query, [*columns.start(), y, z], run, traversal)?;
                } else {
                    for x in [home[0] - ring, home[0] + ring] {
                        if x >= low[0] && x <= high[0] {
                            self.visit_run(query, [x, y, z], 1, traversal)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Test a run of `length` cells along x from `start`.
    fn visit_run(
        &self,
        query: &QueryWindow,
        start: [i64; 3],
        length: i64,
        traversal: &mut Traversal<'_>,
    ) -> Result<(), GeometryStop> {
        let Some(base) = self.cell_index(start) else {
            return Ok(());
        };
        // Charge cell visits in chunks of 128; an interrupted chunk may
        // overcharge but never undercharges.
        for start_offset in (0..length).step_by(128) {
            let end_offset = start_offset.saturating_add(128).min(length);
            traversal.control.charge_operations(
                u64::try_from(end_offset - start_offset).map_err(|_| GeometryStop::Numerical)?,
            )?;
            for offset in start_offset..end_offset {
                let Some(cell) = usize::try_from(offset).ok().map(|step| base + step) else {
                    continue;
                };
                let (Some(&from), Some(&to)) = (self.starts.get(cell), self.starts.get(cell + 1))
                else {
                    continue;
                };
                if from == to {
                    continue;
                }
                self.visit_cell(
                    query,
                    [start[0] + offset, start[1], start[2]],
                    from..to,
                    traversal,
                )?;
            }
        }
        Ok(())
    }

    fn visit_cell(
        &self,
        query: &QueryWindow,
        cell: [i64; 3],
        bucket: Range<u32>,
        traversal: &mut Traversal<'_>,
    ) -> Result<(), GeometryStop> {
        let ceiling = traversal.best.map_or(query.limit_sq, |found| found.distance_sq);
        if self.cell_distance_squared(query.point, cell) > ceiling {
            return Ok(());
        }
        let Some(bucket) = self.items.get(bucket.start as usize..bucket.end as usize) else {
            return Ok(());
        };
        for chunk in bucket.chunks(128) {
            traversal.control.charge_operations(chunk.len() as u64)?;
            for &slot in chunk {
                if traversal.seen_or_mark(slot, self.corners.len()) {
                    continue;
                }
                let slot = slot as usize;
                let Some(corners) = self.corners.get(slot) else {
                    continue;
                };
                // Facet boxes give a conservative lower bound; keep equality so
                // source-id ties stay exact.
                let Some(&(low, high)) = self.facet_bounds.get(slot) else {
                    return Err(GeometryStop::Numerical);
                };
                let floor = (query.point.clamp(low, high) - query.point).length_squared();
                let ceiling = traversal.best.map_or(query.limit_sq, |found| found.distance_sq);
                if floor > ceiling + 32. * f64::EPSILON * ceiling.max(1.) {
                    continue;
                }
                traversal.control.triangle_test(&mut traversal.tests)?;
                let (candidate, feature) =
                    closest_feature_on_triangle(query.point, corners[0], corners[1], corners[2]);
                let distance = (candidate - query.point).length_squared();
                if !distance.is_finite() || !candidate.is_finite() {
                    return Err(GeometryStop::Numerical);
                }
                if distance > query.limit_sq {
                    continue;
                }
                let source = self.sources.get(slot).copied().unwrap_or(u32::MAX);
                // Exact tie: the lower source index wins, as in a full scan.
                #[allow(clippy::float_cmp)]
                let better = match traversal.best {
                    None => true,
                    Some(found) => {
                        distance < found.distance_sq
                            || (distance == found.distance_sq && source < found.source)
                    }
                };
                if better {
                    traversal.best = Some(Candidate {
                        distance_sq: distance,
                        source,
                        point: candidate,
                        slot,
                        feature,
                    });
                }
            }
        }
        Ok(())
    }

    fn with_buckets(mut self, control: &GeometryControl) -> Result<Self, GeometryStop> {
        let cells = cell_count(self.dims);
        let bytes = cells
            .checked_add(1)
            .and_then(|n| n.checked_mul(12))
            .ok_or(GeometryStop::ResourceLimit)?;
        let temporary = control.reserve(bytes)?;
        let mut counts = allocated_vec(cells + 1, control)?;
        for _ in 0..=cells {
            control.charge_operations(1)?;
            counts.push(0u32);
        }
        for &bounds in &self.facet_bounds {
            self.for_each_cell(bounds, control, |cell| {
                counts[cell + 1] = counts[cell + 1]
                    .checked_add(1)
                    .ok_or(GeometryStop::ResourceLimit)?;
                Ok(())
            })?;
        }
        for slot in 1..counts.len() {
            control.charge_operations(1)?;
            counts[slot] = counts[slot]
                .checked_add(counts[slot - 1])
                .ok_or(GeometryStop::ResourceLimit)?;
        }
        let total = counts.last().copied().unwrap_or(0) as usize;
        let resident = control.reserve(
            total
                .checked_add(cells + 1)
                .and_then(|n| n.checked_mul(4))
                .ok_or(GeometryStop::ResourceLimit)?,
        )?;
        let mut items = allocated_vec(total, control)?;
        for _ in 0..total {
            control.charge_operations(1)?;
            items.push(0u32);
        }
        let mut cursor = allocated_vec(counts.len(), control)?;
        for &count in &counts {
            control.charge_operations(1)?;
            cursor.push(count);
        }
        for (triangle, &bounds) in self.facet_bounds.iter().enumerate() {
            let triangle = u32::try_from(triangle).map_err(|_| GeometryStop::ResourceLimit)?;
            self.for_each_cell(bounds, control, |cell| {
                let slot = cursor[cell] as usize;
                if let Some(item) = items.get_mut(slot) {
                    *item = triangle;
                }
                cursor[cell] = cursor[cell]
                    .checked_add(1)
                    .ok_or(GeometryStop::ResourceLimit)?;
                Ok(())
            })?;
        }
        self.starts = counts;
        self.items = items;
        self.memory.push(resident);
        drop(cursor);
        drop(temporary);
        Ok(self)
    }

    fn for_each_cell(
        &self,
        bounds: (DVec3, DVec3),
        control: &GeometryControl,
        mut visit: impl FnMut(usize) -> Result<(), GeometryStop>,
    ) -> Result<(), GeometryStop> {
        let low = self.cell_of(bounds.0);
        let high = self.cell_of(bounds.1);
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    control.charge_operations(1)?;
                    if let Some(cell) = self.cell_index([x, y, z]) {
                        visit(cell)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Grid coordinates of `point`, clamped into the grid.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn cell_of(&self, point: DVec3) -> [i64; 3] {
        let local = (point - self.min) / self.cell;
        let mut out = [0i64; 3];
        for ((slot, raw), dim) in out.iter_mut().zip(local.to_array()).zip(self.dims) {
            let value = if raw.is_finite() { raw.floor() } else { 0.0 };
            *slot = value.clamp(0.0, (dim - 1) as f64) as i64;
        }
        out
    }

    fn cell_index(&self, cell: [i64; 3]) -> Option<usize> {
        flat_index(self.dims, cell)
    }

    /// First shell that can hold something, from the coarse gap count around `home`.
    fn first_ring(&self, home: [i64; 3]) -> i64 {
        let block = [home[0] / COARSE_BLOCK, home[1] / COARSE_BLOCK, home[2] / COARSE_BLOCK];
        let Some(gap) = flat_index(self.blocks, block).and_then(|flat| self.gaps.get(flat)) else {
            return 0;
        };
        if *gap == 0 {
            return 0;
        }
        let reach = i64::from(*gap) - 1;
        let mut clear = i64::MAX;
        for axis in 0..3 {
            let low = (block[axis] - reach) * COARSE_BLOCK;
            let high = (block[axis] + reach) * COARSE_BLOCK + COARSE_BLOCK - 1;
            clear = clear.min(home[axis] - low).min(high - home[axis]);
        }
        clear.saturating_add(1).max(0)
    }

    /// Record, per coarse block, how many blocks away the nearest occupied one is,
    /// so a query in open space skips the void it sits in.
    fn with_gaps(mut self, control: &GeometryControl) -> Result<Self, GeometryStop> {
        let blocks = [
            block_count(self.dims[0]),
            block_count(self.dims[1]),
            block_count(self.dims[2]),
        ];
        let count = cell_count(blocks);
        let memory = control.reserve(count)?;
        let mut gaps = allocated_vec(count, control)?;
        for _ in 0..count {
            control.charge_operations(1)?;
            gaps.push(u8::MAX);
        }
        let mut cell = 0usize;
        for z in 0..self.dims[2] {
            for y in 0..self.dims[1] {
                for x in 0..self.dims[0] {
                    control.charge_operations(1)?;
                    let occupied = self.starts.get(cell) != self.starts.get(cell + 1);
                    cell += 1;
                    if occupied {
                        if let Some(entry) = flat_index(blocks, [x / COARSE_BLOCK, y / COARSE_BLOCK, z / COARSE_BLOCK])
                            .and_then(|flat| gaps.get_mut(flat))
                        {
                            *entry = 0;
                        }
                    }
                }
            }
        }
        sweep(blocks, &mut gaps, true, control)?;
        sweep(blocks, &mut gaps, false, control)?;
        self.blocks = blocks;
        self.gaps = gaps;
        self.memory.push(memory);
        Ok(self)
    }

    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn cell_distance_squared(&self, point: DVec3, cell: [i64; 3]) -> f64 {
        let low = self.min + DVec3::new(cell[0] as f64, cell[1] as f64, cell[2] as f64) * self.cell;
        let high = low + DVec3::splat(self.cell);
        (point.clamp(low, high) - point).length_squared()
    }
}

fn mapped_normal(matrix: DMat3, normal: DVec3) -> Option<DVec3> {
    let transformed = matrix * normal;
    let scale = transformed.abs().max_element();
    if !transformed.is_finite() || scale <= 0. {
        return None;
    }
    let normalized = (transformed / scale).normalize_or_zero();
    (normalized.is_finite() && normalized.length_squared() > 0.).then_some(normalized)
}

pub(super) fn allocated_vec<T>(
    capacity: usize,
    control: &GeometryControl,
) -> Result<Vec<T>, GeometryStop> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(capacity)
        .map_err(|_| control.stop(GeometryStop::ResourceLimit))?;
    Ok(values)
}

#[cfg(test)]
mod tests;
