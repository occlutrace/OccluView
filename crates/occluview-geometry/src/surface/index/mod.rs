//! Uniform-grid index for exact nearest-point queries over a triangle soup.
//! Rings are pruned by a box lower bound; ties go to the lower source index.

use std::ops::Range;

use glam::{DAffine3, DMat3, DVec3};

use super::grid::{COARSE_BLOCK, flat_index};
use super::meter::WorkMeter;
use super::topology::Topology;
use super::{BuildOutcome, GeometryControl, GeometryMemory, GeometryStop, QueryOutcome, Soup};
use crate::{ClosestTriangleFeature, closest_feature_on_triangle};

mod buckets;
mod build;

/// Doubled triangle area at or below which a face is degenerate.
pub const MIN_DOUBLE_AREA: f64 = 1e-12;

const CELL_EDGE_FACTOR: f64 = 2.0;

/// Smallest absolute cosine between a query offset and the pseudonormal that still puts the
/// query over a border hit rather than past the border; about 15 degrees.
const MIN_BORDER_ALIGNMENT: f64 = 0.966;

/// Cell ceiling of an ordinary scan; the cell doubles until the count fits.
const MAX_CELLS: usize = 4_000_000;

/// Cells a very large scan may have for each of its triangles, when that is more than
/// [`MAX_CELLS`]: with fewer, hundreds of triangles share a cell and every query reads them all.
const CELLS_PER_TRIANGLE: usize = 3;

#[derive(Clone, Copy)]
struct Candidate {
    distance_sq: f64,
    source: u32,
    point: DVec3,
    slot: usize,
    feature: ClosestTriangleFeature,
}

struct Traversal<'a> {
    best: Option<Candidate>,
    triangle_tests: u64,
    meter: &'a mut WorkMeter,
    // Bucket overlap repeats work; the cache removes it without changing pruning or ties.
    tested: &'a mut [u64; 1024],
    generation: u32,
    hint: Option<(usize, [DVec3; 3])>,
}

impl Traversal<'_> {
    fn seen_or_mark(&mut self, slot: u32, triangles: usize) -> bool {
        // Small indexes map directly, larger ones hash; the shift must match the table length.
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

/// Reusable query state that keeps the tested-slot cache and facet hint across queries.
pub struct SurfaceQueryScratch {
    tested: [u64; 1024],
    generation: u32,
    hint: Option<(usize, [DVec3; 3])>,
    meter: WorkMeter,
    _memory: GeometryMemory,
}

impl SurfaceQueryScratch {
    /// Reserve the scratch once and release it on drop.
    ///
    /// # Errors
    /// Fails when the control is stopped or its memory ceiling rejects the scratch bytes.
    pub fn new(control: &GeometryControl) -> Result<Self, GeometryStop> {
        let memory = control.reserve(size_of::<Self>())?;
        Ok(Self {
            tested: [0; 1024],
            generation: 0,
            hint: None,
            meter: WorkMeter::new(control),
            _memory: memory,
        })
    }

    fn begin(&mut self) -> Result<(), GeometryStop> {
        if let Some(stop) = self.meter.control().checkpoint() {
            return Err(stop);
        }
        if self.generation == u32::MAX {
            for chunk in self.tested.chunks_mut(128) {
                self.meter.charge_operations(chunk.len() as u64)?;
                chunk.fill(0);
            }
            self.generation = 0;
        }
        self.generation += 1;
        Ok(())
    }
}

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

/// Nearest surface point and the primitive that produced it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceHit {
    /// Closest point on the surface, in the query frame.
    pub point: DVec3,
    /// Unit normal in the query frame: inverse-transpose image, or transformed triangle normal.
    pub normal: DVec3,
    /// Triangle ordinal in `Soup::indices`, counted in three-index groups.
    pub triangle: u32,
    /// Unit pseudonormal of the closest feature; `(query - point) · pseudo_normal` gives the side.
    pub pseudo_normal: DVec3,
    /// Whether the closest feature lies on an open mesh boundary.
    pub on_border: bool,
}

impl SurfaceHit {
    /// Whether `query` lies past the open border it hit, where there is no surface to be
    /// above or below; the distance is then coverage, not a signed deviation or a depth.
    #[must_use]
    pub fn is_beyond_border(&self, query: DVec3) -> bool {
        let offset = query - self.point;
        self.on_border
            && offset.dot(self.pseudo_normal).abs() < offset.length() * MIN_BORDER_ALIGNMENT
    }
}

/// Uniform grid index for exact nearest-triangle queries.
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
    topology: Topology,
    surface_area_mm2: f64,
    memory: Vec<GeometryMemory>,
    query_control: Option<GeometryControl>,
    default_control: GeometryControl,
    normal_frame_valid: bool,
}

impl SurfaceIndex {
    /// Build a full index; `None` when no usable triangle survives or an allocation is refused.
    #[must_use]
    pub fn build(soup: Soup<'_>) -> Option<Self> {
        match Self::build_controlled(soup, DAffine3::IDENTITY, &GeometryControl::unlimited()) {
            BuildOutcome::Complete(index) => Some(index),
            BuildOutcome::Partial { .. } | BuildOutcome::Empty => None,
        }
    }

    /// Build in `local_to_query`; `Complete` holds the index, a stop or non-finite mapped
    /// geometry is `Partial`, and no kept facet is `Empty`.
    pub fn build_controlled(
        soup: Soup<'_>,
        local_to_query: DAffine3,
        control: &GeometryControl,
    ) -> BuildOutcome<Self> {
        match Self::try_build(soup, local_to_query, control) {
            Ok(Some(index)) => BuildOutcome::Complete(index),
            Ok(None) => BuildOutcome::Empty,
            Err(reason) => BuildOutcome::Partial { reason },
        }
    }

    /// Use `control` for later [`Self::nearest`] calls; it cannot be cleared.
    pub fn set_query_control(&mut self, control: GeometryControl) {
        self.query_control = Some(control);
    }

    /// Resident bytes charged to the build control; covers stored array capacities,
    /// not a heap measurement.
    pub fn resident_size_bytes(&self) -> u64 {
        self.memory.iter().fold(0u64, |sum, allocation| {
            sum.saturating_add(allocation.bytes())
        })
    }

    /// Query control set by `set_query_control`, if any.
    pub fn query_control(&self) -> Option<&GeometryControl> {
        self.query_control.as_ref()
    }

    /// Iterate `(source, corners, normal)` per indexed triangle in build order, in the query frame.
    pub fn triangles(&self) -> impl Iterator<Item = (u32, [DVec3; 3], DVec3)> + '_ {
        self.sources
            .iter()
            .copied()
            .zip(self.corners.iter().copied())
            .zip(self.normals.iter().copied())
            .map(|((source, points), normal)| (source, points, normal))
    }

    /// Whether every edge of a kept triangle has at most two total uses (connectors
    /// included), zero net kept direction when used twice, and every kept facet normal maps.
    pub fn orientation_coherent(&self) -> bool {
        self.topology.orientation_coherent && self.normal_frame_valid
    }

    /// Grid cell edge length in query units.
    #[must_use]
    pub fn cell_size(&self) -> f64 {
        self.cell
    }

    /// Number of indexed triangles.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.corners.len()
    }

    /// Summed query-frame area of the indexed triangles; square millimeters in a millimeter frame.
    #[must_use]
    pub fn surface_area_mm2(&self) -> f64 {
        self.surface_area_mm2
    }

    /// Axis-aligned bounds of the indexed triangles in the query frame, as `(min, max)`.
    #[must_use]
    pub fn bounds(&self) -> (DVec3, DVec3) {
        (self.min, self.max)
    }

    /// Query-frame bounds of each component of kept facets after welding identical positions.
    #[must_use]
    pub fn component_bounds(&self) -> &[(DVec3, DVec3)] {
        &self.components
    }

    /// Closest point within `radius` (inclusive); `None` outside reach, invalid input, interrupted.
    #[must_use]
    pub fn nearest(&self, point: DVec3, radius: f64) -> Option<SurfaceHit> {
        let control = self.query_control.as_ref().unwrap_or(&self.default_control);
        match self.nearest_controlled(point, radius, control) {
            QueryOutcome::Complete(hit) => hit,
            QueryOutcome::Interrupted { .. } => None,
        }
    }

    /// Use `control`; `Complete(None)` for invalid input or no hit; `Interrupted` keeps best hit.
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

    /// Reuse `scratch` (and its control); records the best facet in it as the next default hint.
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
            triangle_tests: 0,
            meter: &mut scratch.meter,
            tested: &mut scratch.tested,
            generation: scratch.generation,
            hint: scratch.hint,
        };
        let outcome = self.query(point, radius, &mut traversal);
        let hit = traversal.best.map(|found: Candidate| {
            self.surface_hit(found.slot, found.source, found.point, found.feature)
        });
        scratch.hint = traversal.best.and_then(|found| {
            self.corners
                .get(found.slot)
                .copied()
                .map(|corners| (found.slot, corners))
        });
        match outcome {
            Ok(()) => QueryOutcome::Complete(hit),
            Err(reason) => {
                // WorkLimit and Numerical stay local; others record on scratch.control if attached.
                if self.query_control.is_some()
                    && !matches!(reason, GeometryStop::WorkLimit | GeometryStop::Numerical)
                {
                    scratch.meter.control().stop(reason);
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
        traversal.meter.begin_query()?;
        if !point.is_finite() || !radius.is_finite() || radius <= 0.0 {
            return Ok(());
        }
        // The radius is inclusive: squaring a rounded distance may round below it.
        let limit_sq = radius * radius * (1.0 + 4.0 * f64::EPSILON);
        if box_distance_squared(point, self.min, self.max) > limit_sq {
            return Ok(());
        }
        // The hint facet gives an upper bound when its stored corners match.
        if let Some((slot, corners)) = traversal.hint
            && self.corners.get(slot) == Some(&corners)
        {
            traversal
                .meter
                .triangle_test(&mut traversal.triangle_tests)?;
            let (candidate, feature) =
                closest_feature_on_triangle(point, corners[0], corners[1], corners[2]);
            let distance = (candidate - point).length_squared();
            if !distance.is_finite() || !candidate.is_finite() {
                return Err(GeometryStop::Numerical);
            }
            let slot_id = u32::try_from(slot).map_err(|_| GeometryStop::Numerical)?;
            traversal.seen_or_mark(slot_id, self.corners.len());
            if distance <= limit_sq {
                traversal.best = Some(Candidate {
                    distance_sq: distance,
                    source: self.sources.get(slot).copied().unwrap_or(u32::MAX),
                    point: candidate,
                    slot,
                    feature,
                });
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
            limit_sq,
            home: self.cell_of(point),
            low: self.cell_of(point - reach),
            high: self.cell_of(point + reach),
        };

        for ring in self.first_ring(query.home)..=query.rings() {
            traversal.meter.charge_operations(1)?;
            let ceiling = traversal
                .best
                .map_or(query.limit_sq, |found| found.distance_sq);
            if self.ring_floor(&query, ring) > ceiling + 32. * f64::EPSILON * ceiling.max(1.) {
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

    /// Lower bound on squared distance to cell ring `ring`; infinity when the ring has no cells.
    #[allow(
        clippy::cast_precision_loss,
        reason = "grid cell coordinates fit f64 exactly (at most 13 billion cells)"
    )]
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
            traversal.meter.charge_operations(1)?;
            let z_edge = (z - home[2]).abs() == ring;
            for y in span(1) {
                traversal.meter.charge_operations(1)?;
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
        // Charge visits in chunks of 128; a chunk may overcharge, never undercharge.
        for start_offset in (0..length).step_by(128) {
            let end_offset = start_offset.saturating_add(128).min(length);
            traversal.meter.charge_operations(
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
        let ceiling = traversal
            .best
            .map_or(query.limit_sq, |found| found.distance_sq);
        if self.cell_distance_squared(query.point, cell)
            > ceiling + 32. * f64::EPSILON * ceiling.max(1.)
        {
            return Ok(());
        }
        let Some(bucket) = self.items.get(bucket.start as usize..bucket.end as usize) else {
            return Ok(());
        };
        for chunk in bucket.chunks(128) {
            traversal.meter.charge_operations(chunk.len() as u64)?;
            for &slot in chunk {
                if traversal.seen_or_mark(slot, self.corners.len()) {
                    continue;
                }
                let slot = slot as usize;
                let Some(corners) = self.corners.get(slot) else {
                    continue;
                };
                // Facet boxes give a lower bound; keep equality so source-id ties stay exact.
                let Some(&(low, high)) = self.facet_bounds.get(slot) else {
                    return Err(GeometryStop::Numerical);
                };
                let floor = box_distance_squared(query.point, low, high);
                let ceiling = traversal
                    .best
                    .map_or(query.limit_sq, |found| found.distance_sq);
                if floor > ceiling + 32. * f64::EPSILON * ceiling.max(1.) {
                    continue;
                }
                traversal
                    .meter
                    .triangle_test(&mut traversal.triangle_tests)?;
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
                #[allow(
                    clippy::float_cmp,
                    reason = "equal squared distances are compared exactly for the tie break"
                )]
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

    /// Grid cell coordinate of `point`; lanes clamp to `[0, dims - 1]`, NaN is 0.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "clamped cell coordinates and grid dimensions are small integer counts"
    )]
    fn cell_of(&self, point: DVec3) -> [i64; 3] {
        let local = (point - self.min) / self.cell;
        let mut out = [0i64; 3];
        for ((slot, raw), dim) in out.iter_mut().zip(local.to_array()).zip(self.dims) {
            let value = if raw.is_nan() { 0.0 } else { raw.floor() };
            *slot = value.clamp(0.0, (dim - 1) as f64) as i64;
        }
        out
    }

    fn cell_index(&self, cell: [i64; 3]) -> Option<usize> {
        flat_index(self.dims, cell)
    }

    fn first_ring(&self, home: [i64; 3]) -> i64 {
        let block = [
            home[0] / COARSE_BLOCK,
            home[1] / COARSE_BLOCK,
            home[2] / COARSE_BLOCK,
        ];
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

    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "grid cell coordinates and dimensions are small integer counts"
    )]
    fn cell_distance_squared(&self, point: DVec3, cell: [i64; 3]) -> f64 {
        let low = self.min + DVec3::new(cell[0] as f64, cell[1] as f64, cell[2] as f64) * self.cell;
        let high = low + DVec3::splat(self.cell);
        box_distance_squared(point, low, high)
    }
}

/// Squared distance from `point` to the box `low..=high`; `low` must not exceed `high`.
fn box_distance_squared(point: DVec3, low: DVec3, high: DVec3) -> f64 {
    (point.clamp(low, high) - point).length_squared()
}

/// Unit normal after the inverse-transpose map; `None` when the mapped vector is unusable.
///
/// Returns `None` for non-finite transformed vectors or vectors that collapse to zero.
pub fn mapped_normal(matrix: DMat3, normal: DVec3) -> Option<DVec3> {
    let transformed = matrix * normal;
    let scale = transformed.abs().max_element();
    if !transformed.is_finite() || scale <= 0. {
        return None;
    }
    let normalized = (transformed / scale).normalize_or_zero();
    (normalized.is_finite() && normalized.length_squared() > 0.).then_some(normalized)
}

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
