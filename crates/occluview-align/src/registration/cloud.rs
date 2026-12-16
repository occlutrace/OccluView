//! Evenly spaced point clouds of a surface and bounded nearest-point lookup.

use std::collections::HashMap;

use glam::DVec3;

const MAX_GRID_CELLS: usize = 4_000_000;

const MAX_SPLIT: usize = 64;

const MIN_DOUBLE_AREA: f64 = 1e-12;

#[derive(Clone, Copy, Debug)]
pub(super) struct Point {
    pub position: DVec3,
    pub normal: DVec3,
    pub area: f64,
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
    sides: [Bin; 2],
}

pub(super) struct CloudBuilder {
    spacing: f64,
    slots: HashMap<[i32; 3], u32>,
    cells: Vec<Cell>,
    area: f64,
}

impl CloudBuilder {
    /// Empty builder sampling at `spacing` in millimeters; `spacing` must be finite and positive.
    pub(super) fn new(spacing: f64) -> Self {
        Self {
            spacing,
            slots: HashMap::new(),
            cells: Vec::new(),
            area: 0.,
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "scaled coordinates are bounded below 1e9 before flooring to i32"
    )]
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

    #[cfg(test)]
    pub(super) fn add_triangle(&mut self, corners: [DVec3; 3]) {
        self.add_triangle_with_normal(corners, None);
    }

    /// Add one triangle split into at most [`MAX_SPLIT`] steps per edge; `authored_normal` must be a finite unit normal.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "split count clamps to MAX_SPLIT and triangle coordinates are finite"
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
    pub points: Vec<Point>,
    pub spacing: f64,
    min: DVec3,
    max: DVec3,
    cell: f64,
    dims: [usize; 3],
    starts: Vec<u32>,
    order: Vec<u32>,
}

impl Cloud {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "grid dimensions are capped at MAX_GRID_CELLS and point counts fit usize"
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

    pub(super) fn coarser(&self, spacing: f64) -> Self {
        let mut gather = CloudBuilder::new(spacing);
        for point in &self.points {
            gather.add(point.position, point.normal, point.area, point.anchor);
        }
        gather.finish()
    }

    pub(super) fn bounds(&self) -> (DVec3, DVec3) {
        (self.min, self.max)
    }

    #[cfg(test)]
    pub(super) fn area(&self) -> f64 {
        self.points.iter().map(|point| point.area).sum()
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "floored cell coordinates are clamped to +-1e12"
    )]
    fn cell_of(&self, position: DVec3) -> [i64; 3] {
        let scaled = (position - self.min) / self.cell;
        [scaled.x, scaled.y, scaled.z].map(|value| value.floor().clamp(-1e12, 1e12) as i64)
    }

    fn flat_index(&self, [x, y, z]: [usize; 3]) -> usize {
        (z.min(self.dims[2] - 1) * self.dims[1] + y.min(self.dims[1] - 1)) * self.dims[0]
            + x.min(self.dims[0] - 1)
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "inside() checked non-negative coordinates smaller than each dimension"
    )]
    fn members(&self, [x, y, z]: [i64; 3]) -> &[u32] {
        let inside = |value: i64, size: usize| value >= 0 && (value as usize) < size;
        if !(inside(x, self.dims[0]) && inside(y, self.dims[1]) && inside(z, self.dims[2])) {
            return &[];
        }
        let slot = self.flat_index([x as usize, y as usize, z as usize]);
        &self.order[self.starts[slot] as usize..self.starts[slot + 1] as usize]
    }

    fn outside(&self, position: DVec3, radius: f64) -> bool {
        !radius.is_finite()
            || radius <= 0.0
            || self.points.is_empty()
            || !position.is_finite()
            || position.cmplt(self.min - radius).any()
            || position.cmpgt(self.max + radius).any()
    }

    /// Nearest representative at or within `radius` and its squared distance; ties go to the lower ordinal.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "ring count is bounded by the finite radius and cell size"
    )]
    pub(super) fn nearest(&self, position: DVec3, radius: f64) -> Option<(u32, f64)> {
        if self.outside(position, radius) {
            return None;
        }
        let home = self.cell_of(position);
        let reach = (radius / self.cell).ceil() as i64;
        let limit = radius * radius;
        let sizes = self.dims.map(|dim| i64::try_from(dim).unwrap_or(i64::MAX));
        let (mut first, mut last) = (0i64, 0i64);
        for axis in 0..3 {
            let home = home[axis];
            let size = sizes[axis];
            let nearest = if home < 0 {
                -home
            } else if home >= size {
                home - (size - 1)
            } else {
                0
            };
            let farthest = home.abs().max((home - (size - 1)).abs());
            first = first.max(nearest);
            last = last.max(farthest);
        }
        let top = reach.min(last);
        if first > top {
            return None;
        }
        let mut best: Option<(u32, f64)> = None;
        for ring in first..=top {
            let span = |axis: usize| -> Option<(i64, i64)> {
                let home = home[axis];
                let low = (-ring).max(-home);
                let high = ring.min(sizes[axis] - 1 - home);
                (low <= high).then_some((low, high))
            };
            let (Some((zlo, zhi)), Some((ylo, yhi)), Some((xlo, xhi))) =
                (span(2), span(1), span(0))
            else {
                continue;
            };
            let mut visit = |dx: i64, dy: i64, dz: i64| {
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
            for dz in zlo..=zhi {
                let z_edge = dz.abs() == ring;
                for dy in ylo..=yhi {
                    if z_edge || dy.abs() == ring {
                        for dx in xlo..=xhi {
                            visit(dx, dy, dz);
                        }
                    } else {
                        if xlo <= -ring && -ring <= xhi {
                            visit(-ring, dy, dz);
                        }
                        if ring != -ring && xlo <= ring && ring <= xhi {
                            visit(ring, dy, dz);
                        }
                    }
                }
            }
            let safe = ring as f64 * self.cell;
            if best.is_some_and(|(_, distance)| distance <= safe * safe) {
                break;
            }
        }
        best
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "cell coordinates are clamped to the bounded grid"
    )]
    pub(super) fn within(&self, position: DVec3, radius: f64, mut visit: impl FnMut(u32, f64)) {
        if self.outside(position, radius) {
            return;
        }
        let low = self.cell_of(position - radius);
        let high = self.cell_of(position + radius);
        let sizes = self.dims.map(|dim| i64::try_from(dim).unwrap_or(i64::MAX));
        let (xlo, xhi) = (low[0].max(0), high[0].min(sizes[0] - 1));
        let (ylo, yhi) = (low[1].max(0), high[1].min(sizes[1] - 1));
        let (zlo, zhi) = (low[2].max(0), high[2].min(sizes[2] - 1));
        if xlo > xhi || ylo > yhi || zlo > zhi {
            return;
        }
        let limit = radius * radius;
        for z in zlo..=zhi {
            for y in ylo..=yhi {
                for x in xlo..=xhi {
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

    /// Ordinal and absolute offset along the nearest normal; searches `radius` plus one spacing and rejects offsets over `radius` or hits over 1.5 spacings beside `position`.
    pub(super) fn surface_distance(&self, position: DVec3, radius: f64) -> Option<(u32, f64)> {
        let search_radius = radius + self.spacing;
        let search_radius = if search_radius.is_finite() {
            search_radius
        } else {
            radius
        };
        let (ordinal, squared) = self.nearest(position, search_radius)?;
        let point = &self.points[ordinal as usize];
        let offset = (position - point.position).dot(point.normal).abs();
        let beside = (squared - offset * offset).max(0.).sqrt();
        (beside <= self.spacing * 1.5 && offset <= radius).then_some((ordinal, offset))
    }
}

#[cfg(test)]
#[path = "cloud_tests.rs"]
mod tests;
