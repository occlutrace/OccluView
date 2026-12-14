//! Smooth brush: weighted implicit fairing of the footprint, with open-boundary
//! groups and the surrounding one-ring held.

use super::*;

/// Crease threshold: a one-ring neighbor whose absolute offset along the group
/// normal exceeds this fraction of its edge length marks the group as a crease.
const CREASE_OFFSET_RATIO: f64 = 0.25;

/// Cap on one group's travel per stroke, as a multiple of the local smoothing scale, scaled by the group's stamp weight.
const SMOOTH_STROKE_TRAVEL_SHARE: f64 = 2.0;

/// Presents live groups as fairing vertices; a vertex id is a group id.
struct GroupSurface<'a> {
    session: &'a SculptSession,
}

impl crate::FairingSurface for GroupSurface<'_> {
    fn vertex_count(&self) -> usize {
        self.session.topology.group_count()
    }

    fn position(&self, vertex: u32) -> DVec3 {
        self.session.group_v(vertex)
    }

    fn vertex_area(&self, vertex: u32) -> f64 {
        self.session
            .group_area
            .get(vertex as usize)
            .copied()
            .unwrap_or(0.0) as f64
    }

    fn neighbors(&self, vertex: u32) -> &[u32] {
        self.session.topology.neighbors(vertex)
    }
}

impl SculptSession {
    /// Smooth: weighted implicit fairing of the footprint with boundary and one-ring groups held;
    /// crease groups keep the fairing target, other groups move along the normal; travel is capped per stroke.
    pub(super) fn dab_smooth(&mut self, dab: &Dab, region: &[SurfacePoint]) {
        let mut weighted = std::mem::take(&mut self.weights);
        Self::weigh_region_into(region, &mut weighted, |point| {
            self.stamp_weight_at(point, dab)
        });
        let hit_normal = self
            .hit_triangle
            .and_then(|triangle| self.triangle_normal(triangle))
            .unwrap_or(DVec3::ZERO);
        let rate = smooth_rate(dab.strength);
        self.live_kin.gain = (rate * self.dab_dose) as f32;
        self.live_kin.weighted = weighted.len() as u32;
        self.live_kin.hit_sheet = self.hit_triangle.is_some();
        self.live_kin.cx = dab.center.x as f32;
        self.live_kin.cy = dab.center.y as f32;
        self.live_kin.cz = dab.center.z as f32;
        self.live_kin.vx = dab.view.x as f32;
        self.live_kin.vy = dab.view.y as f32;
        self.live_kin.vz = dab.view.z as f32;
        self.live_kin.hn_x = hit_normal.x as f32;
        self.live_kin.hn_y = hit_normal.y as f32;
        self.live_kin.hn_z = hit_normal.z as f32;
        let feature_size_mm = crate::smoothing_scale_mm(dab.radius, dab.strength);
        if weighted.is_empty() || !(feature_size_mm > 0.0) || !(self.dab_dose > 0.0) {
            self.weights = weighted;
            return;
        }

        let selection = self.build_smooth_selection(&weighted, rate);

        let mut targets: Vec<(u32, DVec3)> = Vec::new();
        let mut scratch = std::mem::take(&mut self.fairing_scratch);
        crate::fair_selection_preserving(
            &GroupSurface { session: &*self },
            &selection,
            feature_size_mm,
            &mut scratch,
            &mut targets,
        );
        self.fairing_scratch = scratch;

        let proposals = self.plan_smooth_targets(&targets, &weighted, feature_size_mm);
        self.live_kin.proposals = proposals.len() as u32;
        self.commit_even_layer(&proposals, BrushMode::Smooth);
        for &(group, _) in &proposals {
            let moved = (self.group_v(group) - self.pre_group(group)).length();
            if let Some(slot) = self.smooth_stroke_travel.get_mut(group as usize) {
                *slot += moved as f32;
            }
        }
        self.proposals = proposals;
        self.weights = weighted;
    }

    fn build_smooth_selection(&mut self, weighted: &[(u32, f64)], rate: f64) -> Vec<(u32, f64)> {
        let mut selection: Vec<(u32, f64)> = Vec::with_capacity(weighted.len() * 3);
        let generation = self.next_selection_stamp();
        for &(group, weight) in weighted {
            self.selection_stamp[group as usize] = generation;
            let fair_share = if self.group_is_boundary(group) {
                0.0
            } else {
                compounded_share(weight * self.dab_dose, rate)
            };
            selection.push((group, fair_share));
        }
        let painted_rows = selection.len();
        for index in 0..painted_rows {
            let group = selection[index].0;
            for &neighbor in self.topology.neighbors(group) {
                if neighbor as usize >= self.selection_stamp.len()
                    || self.selection_stamp[neighbor as usize] == generation
                    || !self.group_is_live(neighbor)
                {
                    continue;
                }
                self.selection_stamp[neighbor as usize] = generation;
                selection.push((neighbor, 0.0));
            }
        }
        selection
    }

    /// Keep each fairing target only along the group normal unless the group is a crease,
    /// then cap the step at the travel this stroke has left for the group.
    fn plan_smooth_targets(
        &mut self,
        targets: &[(u32, DVec3)],
        weighted: &[(u32, f64)],
        feature_size_mm: f64,
    ) -> Vec<(u32, DVec3)> {
        // A non-crease target keeps only its normal component; tangential
        // motion belongs to live remesh.
        let travel_scale = SMOOTH_STROKE_TRAVEL_SHARE * feature_size_mm;
        let mut travel_weight: crate::hash::FxHashMap<u32, f64> =
            crate::hash::FxHashMap::default();
        for &(group, weight) in weighted {
            travel_weight.entry(group).or_insert(weight.clamp(0.0, 1.0));
        }
        let mut proposals = std::mem::take(&mut self.proposals);
        proposals.clear();
        for &(group, target) in targets {
            let here = self.group_v(group);
            let normal = self.group_n(group).normalize_or_zero();
            let target = if normal.length_squared() <= 1e-24 || self.is_crease(group, here, normal)
            {
                target
            } else {
                here + normal * (target - here).dot(normal)
            };
            let weight = travel_weight.get(&group).copied().unwrap_or(1.0);
            let travelled = self
                .smooth_stroke_travel
                .get(group as usize)
                .copied()
                .unwrap_or(0.0) as f64;
            let remaining = (travel_scale * weight - travelled).max(0.0);
            if remaining <= 0.0 {
                continue;
            }
            let mut step = target - here;
            let length = step.length();
            if length > remaining {
                step *= remaining / length;
            }
            if step.length() > 1e-15 {
                proposals.push((group, here + step));
            }
        }
        proposals
    }

    fn is_crease(&self, group: u32, here: DVec3, normal: DVec3) -> bool {
        self.topology.neighbors(group).iter().any(|&neighbor| {
            let offset = self.group_v(neighbor) - here;
            let distance = offset.length();
            distance > 0.0 && offset.dot(normal).abs() > CREASE_OFFSET_RATIO * distance
        })
    }
}
