//! One dab of a stroke: footprint preparation, brush solve, remesh and per-dab maintenance.

use std::collections::BinaryHeap;

use glam::DVec3;
use occluview_geometry::closest_point_on_triangle;

#[cfg(feature = "parallel")]
use crate::sculpt_session::PAR_FLOOR;
use crate::sculpt_session::grid::GroupGrid;
use crate::sculpt_session::{BrushMode, Dab, RegionQueueEntry, SculptSession, stored_position};
use crate::{RemeshPolicy, SurfacePoint, TipStamp};

mod clay;
mod densify;
mod dose;
mod isotropic;
mod maintenance;
mod path;
mod relax;
mod remesh;
mod smooth;
#[cfg(test)]
mod tests;
mod topology_journal;
mod topology_rows;

pub(super) use remesh::input_spacing_mm;
pub(super) use topology_journal::MaterialEdit;
pub use topology_journal::{TopoJournal, TopoSlice};

const CELLS_PER_BRUSH_RADIUS: f64 = 4.0;

const SHEET_MIN_NORMAL_DOT: f64 = -0.35;

#[derive(Clone, Copy)]
pub(super) struct FlipLimits {
    pub(super) diagonal_limit_mm: f64,
    pub(super) tolerance_mm: f64,
}

#[derive(Clone, Copy)]
pub(super) struct FlipFootprintLimits<'a> {
    pub(super) policy: &'a RemeshPolicy,
    pub(super) target: f64,
    pub(super) tolerance_mm: f64,
}

#[derive(Clone, Copy)]
pub(super) struct CollapseLimits<'a> {
    pub(super) policy: &'a RemeshPolicy,
    pub(super) target: f64,
    pub(super) append_base: u32,
    pub(super) tolerance_mm: f64,
}

fn facing_sign(sheet: Option<DVec3>, view: DVec3) -> f64 {
    match sheet {
        Some(normal) if normal.dot(view) > 0.0 => -1.0,
        _ => 1.0,
    }
}

impl SculptSession {
    /// Apply one brush dab, returning the sorted vertex ids whose position or
    /// normal may have changed.
    /// A rejected dab clears the previous footprint and returns an empty vector.
    pub fn dab(&mut self, dab: &Dab) -> Vec<u32> {
        self.dab_dirty_triangles.clear();
        self.dab_added_parents.clear();
        if !self.prepare_dab(dab) {
            return Vec::new();
        }

        let region_points = std::mem::take(&mut self.region_points);
        self.assign_sheet_axes(dab, &region_points);
        let facing = facing_sign(
            self.hit_triangle.and_then(|t| self.triangle_normal(t)),
            dab.view,
        );
        match dab.mode {
            BrushMode::Smooth => self.dab_smooth(dab, &region_points),
            BrushMode::Deposit => self.dab_clay(dab, &region_points, facing, 1.0),
            BrushMode::Erode => self.dab_clay(dab, &region_points, facing, -1.0),
            BrushMode::Flatten => self.dab_flatten(dab, &region_points),
            BrushMode::Relax => self.dab_relax(dab, &region_points),
        }
        self.region_points = region_points;
        // Reset per dab so topology operation counts cover this dab only.
        self.dab_topo_ops = 0;
        if self.live_topology_open() {
            let policy = self.step_remesh_policy();
            let target = self.target_edge_mm(dab.radius, &policy);
            if let Some(target) = target {
                self.isotropic_cycle(dab, &policy, target);
            }
        }
        let topology_changed = self.topo_mark() != self.dab_topo_mark;
        if topology_changed {
            self.topo_revision = self.topo_revision.next();
        }
        self.after_dab_maintenance()
    }

    /// Validate `dab`, reseed a stale hit, and snapshot the footprint; `false`
    /// leaves the mesh unchanged.
    pub(super) fn prepare_dab(&mut self, dab: &Dab) -> bool {
        self.wall_facing = None;
        self.dab_groups.clear();
        self.region_points.clear();
        let view_length = dab.view.length();
        if !dab.center.is_finite()
            || !dab.view.is_finite()
            || !view_length.is_finite()
            || view_length <= 1e-12
            || !dab.radius.is_finite()
            || dab.radius <= 0.0
            || !dab.strength.is_finite()
            || dab.strength <= 0.0
        {
            return false;
        }
        let seed_is_current = self.hit_triangle.is_some_and(|triangle| {
            let Some([a, b, c]) = self.topology.triangle(triangle) else {
                return false;
            };
            let closest = closest_point_on_triangle(
                dab.center,
                self.group_v(a),
                self.group_v(b),
                self.group_v(c),
            );
            (closest - dab.center).length() <= (dab.radius * 1e-3).max(1e-4)
        });
        if !seed_is_current {
            let view = dab.view.normalize_or_zero();
            let origin = dab.center - (view * (dab.radius * 2.0 + 1.0));
            // The raycast updates `hit_triangle`; its hit point and normal are unused here.
            let _ = self.raycast(origin, view);
        }
        let Some(seed_triangle) = self.hit_triangle else {
            return false;
        };
        let sheet_normal = self.triangle_normal(seed_triangle);
        let flood_radius = dab.radius;
        if dab.mode == BrushMode::Smooth {
            self.build_smooth_region(seed_triangle, dab);
        } else {
            self.build_region(seed_triangle, dab.center, flood_radius, sheet_normal);
        }
        if self.region_points.is_empty() {
            return false;
        }
        // Take the baseline unconditionally: a dab that skips remesh still compares against it.
        self.dab_topo_mark = self.topo_mark();
        self.snapshot_region();
        true
    }

    fn rebuild_brush_grid(&mut self, cell_size: f64) {
        let origin = self.brush_grid.origin();
        let topology = &self.topology;
        let verts = &self.verts;
        self.brush_grid = GroupGrid::build_with_cell_size(
            (0..topology.group_count() as u32).map(|group| {
                let vertex = topology.representative(group) as usize * 3;
                DVec3::new(
                    verts[vertex] as f64,
                    verts[vertex + 1] as f64,
                    verts[vertex + 2] as f64,
                )
            }),
            origin,
            cell_size,
        );
    }

    /// Record `radius` on the first call; rebuild when `radius` leaves its build window.
    fn sync_brush_grid_for_radius(&mut self, radius: f64) {
        if self.brush_grid_radius <= 0.0 {
            self.brush_grid_radius = radius;
            return;
        }
        if (0.6..=1.7).contains(&(radius / self.brush_grid_radius)) {
            return;
        }
        let cell = (radius / CELLS_PER_BRUSH_RADIUS).max(1e-6);
        self.rebuild_brush_grid(cell);
        self.brush_grid_radius = radius;
    }

    /// Flood the footprint from the seed through faces whose normal dot the carried
    /// normal exceeds `SHEET_MIN_NORMAL_DOT`.
    fn build_region(
        &mut self,
        seed_triangle: u32,
        center: DVec3,
        radius: f64,
        sheet_normal: Option<DVec3>,
    ) {
        let mut points = std::mem::take(&mut self.region_points);
        points.clear();
        if radius <= 0.0 || !radius.is_finite() {
            self.region_points = points;
            return;
        }
        let Some(seed_groups) = self.topology.triangle(seed_triangle) else {
            self.region_points = points;
            return;
        };
        self.sync_brush_grid_for_radius(radius);
        let mut candidates = std::mem::take(&mut self.region_candidates);
        let swept = self.path_is_active();
        if swept {
            self.path_candidates(radius, &mut candidates);
        } else {
            self.brush_grid
                .query_radius(center, radius, &mut candidates);
        }
        let in_disc = self.next_stamp();
        self.mark_region_candidates(&candidates, center, radius, in_disc);
        let mut queue = std::mem::take(&mut self.region_heap);
        queue.clear();
        let seeds = self.region_seeds(seed_groups, sheet_normal, swept);
        self.seed_region_queue(&seeds, in_disc, center, &mut queue);
        self.flood_region(&mut queue, in_disc);
        self.collect_region_points(&candidates, in_disc, center, &mut points);
        self.region_heap = queue;
        self.region_candidates = candidates;
        self.region_points = points;
    }

    fn mark_region_candidates(
        &mut self,
        candidates: &[u32],
        center: DVec3,
        radius: f64,
        in_disc: u32,
    ) {
        for &group in candidates {
            if self.support_distance(self.group_v(group), center) <= radius {
                self.group_stamp[group as usize] = in_disc;
                self.region_distance[group as usize] = f64::INFINITY;
            }
        }
    }

    fn region_seeds(
        &self,
        seed_groups: [u32; 3],
        sheet_normal: Option<DVec3>,
        swept: bool,
    ) -> Vec<(u32, DVec3)> {
        let seed_normal = sheet_normal.unwrap_or(DVec3::ZERO).normalize_or_zero();
        let mut seeds: Vec<(u32, DVec3)> = seed_groups
            .into_iter()
            .map(|group| (group, seed_normal))
            .collect();
        if swept {
            for index in 0..self.dab_path.len() {
                let triangle = self.dab_path[index].triangle;
                let Some(corners) = self.topology.triangle(triangle) else {
                    continue;
                };
                let normal = self
                    .triangle_normal(triangle)
                    .unwrap_or(seed_normal)
                    .normalize_or_zero();
                seeds.extend(corners.into_iter().map(|group| (group, normal)));
            }
        }
        seeds
    }

    fn seed_region_queue(
        &mut self,
        seeds: &[(u32, DVec3)],
        in_disc: u32,
        center: DVec3,
        queue: &mut BinaryHeap<RegionQueueEntry>,
    ) {
        for &(group, normal) in seeds {
            if self.group_stamp[group as usize] == in_disc {
                let distance = self.support_distance(self.group_v(group), center);
                if distance + 1e-12 >= self.region_distance[group as usize] {
                    continue;
                }
                self.region_distance[group as usize] = distance;
                self.region_normal[group as usize] =
                    [normal.x as f32, normal.y as f32, normal.z as f32];
                queue.push(RegionQueueEntry { group, distance });
            }
        }
    }

    fn flood_region(&mut self, queue: &mut BinaryHeap<RegionQueueEntry>, in_disc: u32) {
        while let Some(RegionQueueEntry { group, distance }) = queue.pop() {
            if distance > self.region_distance[group as usize] + 1e-12 {
                continue;
            }
            let carried = self.region_normal[group as usize];
            let carried = DVec3::new(carried[0] as f64, carried[1] as f64, carried[2] as f64);
            // Positions never move mid-flood, so read the popped position once.
            let here = self.group_v(group);
            let neighbor_count = self.topology.neighbors(group).len();
            for slot in 0..neighbor_count {
                let neighbor = self.topology.neighbors(group)[slot];
                if self
                    .group_retired
                    .get(neighbor as usize)
                    .copied()
                    .unwrap_or(true)
                {
                    continue;
                }
                if self.group_stamp[neighbor as usize] != in_disc {
                    continue;
                }
                let next = distance + (self.group_v(neighbor) - here).length();
                if !(next + 1e-12 < self.region_distance[neighbor as usize]) {
                    continue;
                }
                let Some(next_normal) = self.carried_edge_normal(group, neighbor, carried) else {
                    continue;
                };
                self.region_distance[neighbor as usize] = next;
                self.region_normal[neighbor as usize] = [
                    next_normal.x as f32,
                    next_normal.y as f32,
                    next_normal.z as f32,
                ];
                queue.push(RegionQueueEntry {
                    group: neighbor,
                    distance: next,
                });
            }
        }
    }

    fn collect_region_points(
        &self,
        candidates: &[u32],
        in_disc: u32,
        center: DVec3,
        points: &mut Vec<SurfacePoint>,
    ) {
        for &group in candidates {
            let distance = self.region_distance[group as usize];
            if self.group_stamp[group as usize] == in_disc && distance.is_finite() {
                points.push(SurfacePoint {
                    group,
                    distance: self.support_distance(self.group_v(group), center),
                });
            }
        }
    }

    /// Transport the sheet normal one edge; an opposite sheet has no compatible face.
    fn carried_edge_normal(&self, a: u32, b: u32, carried: DVec3) -> Option<DVec3> {
        let mut best = None;
        let mut best_dot = f64::NEG_INFINITY;
        for &triangle in self.topology.edge_triangles(a, b).iter() {
            let Some(normal) = self.triangle_normal(triangle) else {
                continue;
            };
            let normal = normal.normalize_or_zero();
            let dot = normal.dot(carried);
            if (carried.length() <= 1e-12 || dot >= SHEET_MIN_NORMAL_DOT) && dot > best_dot {
                best = Some(normal);
                best_dot = dot;
            }
        }
        best
    }

    fn snapshot_region(&mut self) {
        let generation = self.next_snapshot_stamp();
        self.dab_groups.clear();
        let count = self.region_points.len();
        for index in 0..count {
            let group = self.region_points[index].group;
            self.snapshot_stamp[group as usize] = generation;
            let rep = self.topology.representative(group) as usize * 3;
            self.pre_pos[group as usize] =
                [self.verts[rep], self.verts[rep + 1], self.verts[rep + 2]];
            self.dab_groups.push(group);
        }
    }

    /// Weight every region point into `out`, keeping positive weights in region order.
    fn weigh_region_into(
        region: &[SurfacePoint],
        out: &mut Vec<(u32, f64)>,
        weigh: impl Fn(SurfacePoint) -> f64 + Sync,
    ) {
        out.clear();
        #[cfg(feature = "parallel")]
        {
            if region.len() >= PAR_FLOOR {
                use rayon::prelude::*;
                out.resize(region.len(), (0, 0.0));
                out.par_iter_mut()
                    .zip(region.par_iter())
                    .for_each(|(slot, &point)| *slot = (point.group, weigh(point)));
                out.retain(|&(_, weight)| weight > 0.0);
                return;
            }
        }
        for &point in region {
            let w = weigh(point);
            if w > 0.0 {
                out.push((point.group, w));
            }
        }
    }

    pub(super) fn weight(&self, point: SurfacePoint, dab: &Dab) -> f64 {
        self.stamp_weight_at(point, dab) * self.sheet_share(point.group)
    }

    fn stamp_weight_at(&self, point: SurfacePoint, dab: &Dab) -> f64 {
        let position = self.group_v(point.group);
        let f = if self.path_is_active() {
            self.path_mean_stamp(position, dab.radius)
        } else {
            Self::tip_weight_or_zero(
                self.brush_tip.stamp(),
                position - dab.center,
                point.distance,
                self.dab_axis,
                dab.radius,
            )
        };
        if f <= 0.0 {
            return 0.0;
        }
        f
    }

    pub(super) fn write_group_position(&mut self, group: u32, position: DVec3) {
        let member_count = self.topology.members(group).len();
        for member_index in 0..member_count {
            let vertex = self.topology.members(group)[member_index];
            self.record_stroke_vertex(vertex);
            self.set_v(vertex, position);
        }
        self.brush_grid.relocate(group, stored_position(position));
    }

    fn footprint_axis(&self, weighted: &[(u32, f64)]) -> DVec3 {
        let mut sum = DVec3::ZERO;
        let mut total = 0.0_f64;
        for &(group, weight) in weighted {
            let axis = self.sheet_axis_of(group).normalize_or_zero();
            if axis.length_squared() <= 1e-24 {
                continue;
            }
            let weight = weight * self.group_area[group as usize].max(1e-12) as f64;
            sum += axis * weight;
            total += weight;
        }
        // Axes that cancel leave rounding noise, which names no direction.
        if sum.length() > total * 1e-12 {
            sum.normalize()
        } else {
            self.pointer_sheet_axis()
        }
    }

    fn tip_weight_or_zero(
        tip: TipStamp,
        offset: DVec3,
        distance: f64,
        axis: Option<DVec3>,
        radius: f64,
    ) -> f64 {
        if distance >= radius || radius <= 0.0 || !distance.is_finite() || !radius.is_finite() {
            return 0.0;
        }
        crate::stamp_weight(tip, offset, distance, axis, radius)
    }

    /// Journal lengths `(rewired, collapsed, added_verts, added_tris)` for detecting
    /// topology edits.
    fn topo_mark(&self) -> (usize, usize, usize, usize) {
        (
            self.topo_journal.rewired.len(),
            self.topo_journal.collapsed.len(),
            self.topo_journal.added_verts.len(),
            self.topo_journal.added_tris.len(),
        )
    }
}
