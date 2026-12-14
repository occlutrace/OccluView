//! Evenly spaced point clouds of a surface and bounded nearest-point lookup.
//! Each cell and facing holds at most one representative, and cells keep the
//! order in which they were first filled.

use std::collections::HashMap;

use glam::DVec3;

/// Upper bound on lookup-grid cells; the cell size grows until the grid fits.
const MAX_GRID_CELLS: usize = 4_000_000;

/// Most steps each triangle edge is cut into when sampling.
const MAX_SPLIT: usize = 64;

/// Double area at or below this is treated as no surface.
const MIN_DOUBLE_AREA: f64 = 1e-12;

#[derive(Clone, Copy, Debug)]
pub(super) struct Point {
    /// Area-weighted mean position of the patch, in millimeters.
    pub position: DVec3,
    /// Unit normal of the patch.
    pub normal: DVec3,
    /// Area the patch stands for, in square millimeters.
    pub area: f64,
    /// Position of the largest sample piece in the bin, in mm; probes are placed here.
    pub anchor: DVec3,
}

#[derive(Clone, Copy, Default)]
struct Bin {
    position: DVec3,
    normal: DVec3,
    area: f64,
    anchor: DVec3,
    anchor_area: f64,
}

impl Bin {
    fn add(&mut self, position: DVec3, normal: DVec3, area: f64, anchor: DVec3) {
        self.position += position * area;
        self.normal += normal * area;
        self.area += area;
        if area > self.anchor_area {
            self.anchor = anchor;
            self.anchor_area = area;
        }
    }

    fn point(&self) -> Option<Point> {
        let normal = self.normal.try_normalize()?;
        (self.area > 0.).then(|| Point {
            position: self.position / self.area,
            normal,
            area: self.area,
            anchor: self.anchor,
        })
    }
}

struct Cell {
    facing: DVec3,
    /// Bins for surface facing with and against the cell's first normal.
    sides: [Bin; 2],
}

pub(super) struct CloudBuilder {
    spacing: f64,
    slots: HashMap<[i32; 3], u32>,
    cells: Vec<Cell>,
    area: f64,
}

impl CloudBuilder {
    pub(super) fn new(spacing: f64) -> Self {
        Self {
            spacing,
            slots: HashMap::new(),
            cells: Vec::new(),
            area: 0.,
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn key(&self, position: DVec3) -> Option<[i32; 3]> {
        let scaled = position / self.spacing;
        (scaled.is_finite() && scaled.abs().max_element() < 1e9).then(|| {
            [
                scaled.x.floor() as i32,
                scaled.y.floor() as i32,
                scaled.z.floor() as i32,
            ]
        })
    }

    /// Add one sample; a non-finite or extreme position is dropped without counting
    /// its area.
    fn add(&mut self, position: DVec3, normal: DVec3, area: f64, anchor: DVec3) {
        let Some(key) = self.key(position) else {
            return;
        };
        let cells = &mut self.cells;
        let slot = *self.slots.entry(key).or_insert_with(|| {
            cells.push(Cell {
                facing: normal,
                sides: [Bin::default(); 2],
            });
            u32::try_from(cells.len() - 1).unwrap_or(u32::MAX)
        });
        let Some(cell) = cells.get_mut(slot as usize) else {
            return;
        };
        let side = usize::from(normal.dot(cell.facing) < 0.);
        cell.sides[side].add(position, normal, area, anchor);
        self.area += area;
    }

    /// Add one triangle, cut into at most [`MAX_SPLIT`] steps per edge.
    #[cfg(test)]
    pub(super) fn add_triangle(&mut self, corners: [DVec3; 3]) {
        self.add_triangle_with_normal(corners, None);
    }

    /// Add one triangle, split into at most [`MAX_SPLIT`] steps per edge; a given
    /// `authored_normal` replaces the normal taken from the world winding.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub(super) fn add_triangle_with_normal(
        &mut self,
        [apex, left, right]: [DVec3; 3],
        authored_normal: Option<DVec3>,
    ) {
        let (along, across) = (left - apex, right - apex);
        let cross = along.cross(across);
        let double_area = cross.length();
        if !(double_area.is_finite() && double_area > MIN_DOUBLE_AREA) {
            return;
        }
        let normal = authored_normal.unwrap_or(cross / double_area);
        let area = double_area * 0.5;
        let longest = along
            .length()
            .max(across.length())
            .max((right - left).length());
        let split = ((longest / self.spacing).ceil() as usize).clamp(1, MAX_SPLIT);
        let step = 1. / split as f64;
        let share = area * step * step;
        // `thirds` is 1 for an upright piece, 2 for an inverted one.
        let centre = |row: usize, column: usize, thirds: f64| {
            apex + along * ((row as f64 + thirds / 3.) * step)
                + across * ((column as f64 + thirds / 3.) * step)
        };
        for row in 0..split {
            for column in 0..split - row {
                let upright = centre(row, column, 1.);
                self.add(upright, normal, share, upright);
                if column + 1 < split - row {
                    let inverted = centre(row, column, 2.);
                    self.add(inverted, normal, share, inverted);
                }
            }
        }
    }

    /// Total area of the samples added, in square millimeters; includes samples
    /// whose bin has no usable weighted normal.
    pub(super) fn area(&self) -> f64 {
        self.area
    }

    pub(super) fn finish(self) -> Cloud {
        let points: Vec<Point> = self
            .cells
            .iter()
            .flat_map(|cell| cell.sides.iter().filter_map(Bin::point))
            .collect();
        Cloud::new(points, self.spacing)
    }
}

pub(super) struct Cloud {
    /// Representatives in insertion order.
    pub points: Vec<Point>,
    /// Sampling spacing of the cloud, in millimeters.
    pub spacing: f64,
    /// Lower corner of the representative bounds, in work-frame millimeters.
    min: DVec3,
    /// Upper corner of the representative bounds, in work-frame millimeters.
    max: DVec3,
    /// Lookup cell side in millimeters; at least twice the spacing.
    cell: f64,
    /// Cell counts along each axis, in x, y, z order.
    dims: [usize; 3],
    /// Start of every cell's run in `order`, plus one past the last.
    starts: Vec<u32>,
    /// Point ordinals grouped by grid cell; the runs are in `starts`.
    order: Vec<u32>,
}

impl Cloud {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn new(points: Vec<Point>, spacing: f64) -> Self {
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        for point in &points {
            min = min.min(point.position);
            max = max.max(point.position);
        }
        if points.is_empty() {
            (min, max) = (DVec3::ZERO, DVec3::ZERO);
        }
        let mut cell = spacing.max(1e-6) * 2.;
        let dims_for = |cell: f64| {
            let extent = (max - min) / cell;
            [extent.x, extent.y, extent.z].map(|e| (e.floor() as usize).saturating_add(1))
        };
        let mut dims = dims_for(cell);
        while dims
            .iter()
            .try_fold(1usize, |total, &d| total.checked_mul(d))
            .is_none_or(|total| total > MAX_GRID_CELLS)
        {
            cell *= 1.5;
            dims = dims_for(cell);
        }
        let mut cloud = Self {
            points,
            spacing,
            min,
            max,
            cell,
            dims,
            starts: Vec::new(),
            order: Vec::new(),
        };
        let total = dims[0] * dims[1] * dims[2];
        let mut counts = vec![0u32; total + 1];
        let homes: Vec<usize> = cloud
            .points
            .iter()
            .map(|point| {
                let [x, y, z] = cloud.cell_of(point.position);
                cloud.flat_index([x.max(0) as usize, y.max(0) as usize, z.max(0) as usize])
            })
            .collect();
        for &home in &homes {
            counts[home + 1] += 1;
        }
        for slot in 0..total {
            counts[slot + 1] += counts[slot];
        }
        let mut next = counts.clone();
        let mut order = vec![0u32; cloud.points.len()];
        for (ordinal, &home) in homes.iter().enumerate() {
            order[next[home] as usize] = u32::try_from(ordinal).unwrap_or(u32::MAX);
            next[home] += 1;
        }
        cloud.starts = counts;
        cloud.order = order;
        cloud
    }

    /// Rebuild the cloud at `spacing` from the representatives' positions, normals,
    /// areas and anchors.
    pub(super) fn coarser(&self, spacing: f64) -> Self {
        let mut gather = CloudBuilder::new(spacing);
        for point in &self.points {
            gather.add(point.position, point.normal, point.area, point.anchor);
        }
        gather.finish()
    }

    /// Axis-aligned bounds of the representatives in the work frame, in
    /// millimeters; both zero when the cloud is empty.
    pub(super) fn bounds(&self) -> (DVec3, DVec3) {
        (self.min, self.max)
    }

    /// Sum of the representatives' areas, in square millimeters.
    #[cfg(test)]
    pub(super) fn area(&self) -> f64 {
        self.points.iter().map(|point| point.area).sum()
    }

    #[allow(clippy::cast_possible_truncation)]
    fn cell_of(&self, position: DVec3) -> [i64; 3] {
        let scaled = (position - self.min) / self.cell;
        [scaled.x, scaled.y, scaled.z].map(|value| value.floor().clamp(-1e12, 1e12) as i64)
    }

    fn flat_index(&self, [x, y, z]: [usize; 3]) -> usize {
        (z.min(self.dims[2] - 1) * self.dims[1] + y.min(self.dims[1] - 1)) * self.dims[0]
            + x.min(self.dims[0] - 1)
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn members(&self, [x, y, z]: [i64; 3]) -> &[u32] {
        let inside = |value: i64, size: usize| value >= 0 && (value as usize) < size;
        if !(inside(x, self.dims[0]) && inside(y, self.dims[1]) && inside(z, self.dims[2])) {
            return &[];
        }
        let slot = self.flat_index([x as usize, y as usize, z as usize]);
        &self.order[self.starts[slot] as usize..self.starts[slot + 1] as usize]
    }

    fn outside(&self, position: DVec3, radius: f64) -> bool {
        self.points.is_empty()
            || !position.is_finite()
            || position.cmplt(self.min - radius).any()
            || position.cmpgt(self.max + radius).any()
    }

    /// The nearest representative within `radius` and its squared distance; equal
    /// distances resolve to the lower ordinal. `None` when the cloud is empty,
    /// `position` is not finite, or no representative lies within `radius`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub(super) fn nearest(&self, position: DVec3, radius: f64) -> Option<(u32, f64)> {
        if self.outside(position, radius) {
            return None;
        }
        let home = self.cell_of(position);
        let reach = (radius / self.cell).ceil() as i64;
        let limit = radius * radius;
        let mut best: Option<(u32, f64)> = None;
        for ring in 0..=reach {
            for dz in -ring..=ring {
                for dy in -ring..=ring {
                    let shell = dz.abs() == ring || dy.abs() == ring;
                    let mut visit = |dx: i64| {
                        for &ordinal in self.members([home[0] + dx, home[1] + dy, home[2] + dz]) {
                            let distance = self.points[ordinal as usize]
                                .position
                                .distance_squared(position);
                            if distance <= limit
                                && best.is_none_or(|(other, found)| {
                                    distance.total_cmp(&found).then(ordinal.cmp(&other)).is_lt()
                                })
                            {
                                best = Some((ordinal, distance));
                            }
                        }
                    };
                    if shell {
                        (-ring..=ring).for_each(&mut visit);
                    } else {
                        visit(-ring);
                        visit(ring);
                    }
                }
            }
            // Every point not yet visited is at least `ring` cells away.
            let safe = ring as f64 * self.cell;
            if best.is_some_and(|(_, distance)| distance <= safe * safe) {
                break;
            }
        }
        best
    }

    /// Visit every representative at or within `radius`, in millimeters, with its
    /// squared distance; the order is unspecified. A non-finite `position` visits
    /// nothing.
    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn within(&self, position: DVec3, radius: f64, mut visit: impl FnMut(u32, f64)) {
        if self.outside(position, radius) {
            return;
        }
        let low = self.cell_of(position - radius);
        let high = self.cell_of(position + radius);
        let limit = radius * radius;
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    for &ordinal in self.members([x, y, z]) {
                        let distance = self.points[ordinal as usize]
                            .position
                            .distance_squared(position);
                        if distance <= limit {
                            visit(ordinal, distance);
                        }
                    }
                }
            }
        }
    }

    /// Distance to the plane of the nearest representative within one spacing
    /// beyond `radius`. Absent past `radius`, or more than 1.5 spacings beside
    /// the patch.
    pub(super) fn surface_distance(&self, position: DVec3, radius: f64) -> Option<(u32, f64)> {
        let (ordinal, squared) = self.nearest(position, radius + self.spacing)?;
        let point = &self.points[ordinal as usize];
        let offset = (position - point.position).dot(point.normal).abs();
        let beside = (squared - offset * offset).max(0.).sqrt();
        (beside <= self.spacing * 1.5 && offset <= radius).then_some((ordinal, offset))
    }
}

#[cfg(test)]
#[path = "cloud_tests.rs"]
mod tests;
