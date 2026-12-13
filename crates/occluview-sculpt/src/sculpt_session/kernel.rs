//! One dab: prepare, deform, remesh, then maintain rows, budgets and normals.

use super::*;
use occluview_geometry::closest_point_on_triangle;

mod clay;
mod densify;
mod dose;
mod isotropic;
mod maintenance;
mod path;
mod relax;
mod remesh;
mod smooth;
pub(super) mod topology_journal;
mod topology_rows;
#[cfg(test)]
mod tests;

pub use topology_journal::{TopoJournal, TopoSlice};
pub(super) use remesh::input_spacing_mm;

use dose::{compounded_share, layer_depth_mm, smooth_rate};

/// Auto-smooth rim-taper width as a fraction of the radius.
const AUTOSMOOTH_RIM_SHARE: f64 = 0.35;
const CLAY_AUTOSMOOTH_PASSES: usize = 2;
/// Taubin λ/μ for the clay auto-smooth.
const TAUBIN_LAMBDA: f64 = 0.36;
const TAUBIN_MU: f64 = -0.38;
/// Minimum work size for parallel loops. Only present with the `parallel` feature.
#[cfg(feature = "parallel")]
pub(crate) const PAR_FLOOR: usize = 8192;
/// Grid cells spanned by one brush radius.
pub(super) const CELLS_PER_BRUSH_RADIUS: f64 = 4.0;
/// Sheet guard: a quarter-turn ridge stays traversable, a reverse face does not.
const SHEET_MIN_NORMAL_DOT: f64 = -0.35;
impl SculptSession {
    /// Apply one dab; returns every vertex whose position or display normal
    /// changed, including the normal-only one-ring.
    pub fn dab(&mut self, dab: &Dab) -> Vec<u32> {
        self.dab_dirty_triangles.clear();
        self.dab_added_parents.clear();
        if !self.prepare_dab(dab) {
            return Vec::new();
        }

        // Displacement and one isotropic cycle share the dab.
        let region_points = std::mem::take(&mut self.region_points);
        self.assign_sheet_axes(dab, &region_points);
        let facing = facing_sign(
            self.hit_triangle.and_then(|t| self.triangle_normal(t)),
            dab.view,
        );
        self.live_kin.vx = dab.view.x as f32;
        self.live_kin.vy = dab.view.y as f32;
        self.live_kin.vz = dab.view.z as f32;
        self.live_kin.facing = facing as f32;
        self.live_kin.mode = dab.mode as u32;
        self.live_kin.radius = dab.radius as f32;
        self.live_kin.strength = dab.strength as f32;
        let region_len = region_points.len();
        // Count a no-move dab separately from an empty region.
        match dab.mode {
            BrushMode::Smooth => self.dab_smooth(dab, &region_points),
            BrushMode::Deposit => self.dab_clay(dab, &region_points, facing, 1.0),
            BrushMode::Erode => self.dab_clay(dab, &region_points, facing, -1.0),
            BrushMode::Flatten => self.dab_flatten(dab, &region_points),
            BrushMode::Relax => self.dab_relax(dab, &region_points),
        }
        self.region_points = region_points;
        // Flatten writes positions directly and is exempt from commit_even_layer.
        let mut peak = 0.0f64;
        for &group in &self.dab_groups {
            let travel = (self.group_v(group) - self.pre_group(group)).length();
            if travel > peak {
                peak = travel;
            }
        }
        let moved_any = peak > 1e-12;
        // One bounded isotropic cycle repairs the surface the dab made.
        if self.live_topology_open() {
            let policy = self.step_remesh_policy();
            let target = self.target_edge_mm(dab.radius, &policy);
            if let Some(target) = target {
                self.dab_topo_ops = 0;
                self.isotropic_cycle(dab, &policy, target);
            }
        }
        self.live_kin.remesh_ops = self.dab_topo_ops as u32;
        let journal = &self.topo_journal;
        let topology_changed = (
            journal.rewired.len(),
            journal.collapsed.len(),
            journal.added_verts.len(),
            journal.added_tris.len(),
        ) != self.dab_topo_mark;
        if topology_changed {
            self.topo_revision = self.topo_revision.next();
        }
        self.live_kin.peak_move_mm = self.live_kin.peak_move_mm.max(peak as f32);
        diag::bump(|diag| {
            if !moved_any {
                diag.no_move_dabs += 1;
            }
            diag.region_points_total += region_len as u32;
        });
        self.after_dab_maintenance()
    }

    pub(super) fn prepare_dab(&mut self, dab: &Dab) -> bool {
        // The wall axis belongs to one dab; Erode still guarantees its frozen probe.
        self.wall_facing = None;
        if !dab.center.is_finite()
            || !dab.view.is_finite()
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
            // Validate the seed against this dab's centre, or re-pick.
            let view = dab.view.normalize_or_zero();
            let origin = dab.center - (view * (dab.radius * 2.0 + 1.0));
            let _ = self.raycast(origin, view);
        }
        let Some(seed_triangle) = self.hit_triangle else {
            diag::bump(|diag| diag.seed_missing += 1);
            return false;
        };
        // One sheet reference for the whole dab, also the clay "front" direction.
        let sheet_normal = self.triangle_normal(seed_triangle);
        // Every mode floods exactly what it paints.
        let flood_radius = dab.radius;
        self.build_region(seed_triangle, dab.center, flood_radius, sheet_normal);
        if self.region_points.is_empty() {
            diag::bump(|diag| diag.region_empty += 1);
            return false;
        }
        // Publish marks even when the topology dab is skipped.
        {
            let journal = &self.topo_journal;
            self.dab_topo_mark = (
                journal.rewired.len(),
                journal.collapsed.len(),
                journal.added_verts.len(),
                journal.added_tris.len(),
            );
        }
        self.snapshot_region();
        true
    }

    /// Rebuild the brush grid when its cell size is too coarse or fine for `radius`.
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

    /// Connected brush footprint inside `radius`, ordered by a bounded path walk.
    #[allow(clippy::too_many_lines)]
    pub(super) fn build_region(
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
        for &group in &candidates {
            if self.support_distance(self.group_v(group), center) <= radius {
                self.group_stamp[group as usize] = in_disc;
                self.region_distance[group as usize] = f64::INFINITY;
            }
        }
        let mut queue = std::mem::take(&mut self.region_heap);
        queue.clear();
        let seed_normal = sheet_normal.unwrap_or(DVec3::ZERO).normalize_or_zero();
        // A swept footprint grows from every face the pointer crossed.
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
        for (group, normal) in seeds {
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
                // Retired groups hold no faces, so the flood routes around them.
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
                if next + 1e-12 >= self.region_distance[neighbor as usize] {
                    continue;
                }
                let Some(next_normal) = self.carried_edge_normal(group, neighbor, carried) else {
                    continue;
                };
                if next + 1e-12 < self.region_distance[neighbor as usize] {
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
        for &group in &candidates {
            let distance = self.region_distance[group as usize];
            if self.group_stamp[group as usize] == in_disc && distance.is_finite() {
                points.push(SurfacePoint {
                    group,
                    // Path distance picks the patch; the tip law stays isotropic.
                    distance: self.support_distance(self.group_v(group), center),
                });
            }
        }
        self.region_heap = queue;
        self.region_candidates = candidates;
        self.region_points = points;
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

    /// Snapshot the region's pre-dab positions for rollback and maintenance.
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

    /// Weight every region point into `out`, dropping zero weights, in a stable order.
    pub(super) fn weigh_region_into(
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

    /// Brush weight: tip falloff times the selected sheet's support.
    pub(super) fn weight(&self, point: SurfacePoint, dab: &Dab) -> f64 {
        self.stamp_weight_at(point, dab) * self.sheet_share(point.group)
    }

    /// Tip support on the connected footprint. Smoothing has no push direction,
    /// so a fin normal must not erase a selected vertex's dose.
    pub(super) fn stamp_weight_at(&self, point: SurfacePoint, dab: &Dab) -> f64 {
        let position = self.group_v(point.group);
        let f = if self.path_is_active() {
            self.path_mean_stamp(position, dab.radius)
        } else {
            Self::tip_weight_or_zero(
                self.brush_tip,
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

    /// Move every soup member of a group, recording pre-stroke positions.
    pub(super) fn write_group_position(&mut self, group: u32, position: DVec3) {
        let member_count = self.topology.members(group).len();
        for member_index in 0..member_count {
            let vertex = self.topology.members(group)[member_index];
            self.record_stroke_vertex(vertex);
            self.set_v(vertex, position);
        }
        self.brush_grid.relocate(group, stored_position(position));
    }

    /// Area- and falloff-weighted sheet axis of a brush footprint.
    fn footprint_axis(&self, weighted: &[(u32, f64)]) -> DVec3 {
        let mut sum = DVec3::ZERO;
        for &(group, weight) in weighted {
            let axis = self.sheet_axis_of(group).normalize_or_zero();
            if axis.length_squared() <= 1e-24 {
                continue;
            }
            let weight = weight * self.group_area[group as usize].max(1e-12) as f64;
            sum += axis * weight;
        }
        let normal = sum.normalize_or_zero();
        if normal.length_squared() > 1e-24 {
            normal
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
}
