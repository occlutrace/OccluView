//! The Smooth brush: weighted implicit fairing of the brush footprint, with the
//! painted one-ring held, per-group stroke travel capped relative to the local
//! smoothing scale, and positions committed through the layer guard. Creases
//! keep their full motion; live remesh separately preserves the resulting
//! surface.

use super::*;

/// How far, as a fraction of its own length, a neighbour may sit off the tangent
/// plane before the surface there counts as a crease. A flat or gently curved
/// patch stays well under this; a 90-degree edge sits at one.
const CREASE_OFFSET_RATIO: f64 = 0.25;

/// Cap on one group's travel in one stroke, as a multiple of the local smoothing
/// scale and the group's brush falloff. The falloff-scaled cap feathers the
/// correction to nothing at the rim instead of ending in a cliff against the
/// held one-ring.
const SMOOTH_STROKE_TRAVEL_SHARE: f64 = 2.0;

/// Borrowed view of the live welded surface for the uniform operator: one
/// vertex per welded group, neighbours borrowed from the topology.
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

        let mut selection: Vec<(u32, f64)> = Vec::with_capacity(weighted.len() * 3);
        // Selection stamps are separate from `snapshot_stamp`, the per-dab
        // position snapshot that `pre_group` reads.
        let generation = self.next_selection_stamp();
        for &(group, weight) in &weighted {
            self.selection_stamp[group as usize] = generation;
            let fair_share = if self.group_is_boundary(group) {
                0.0
            } else {
                compounded_share(weight * self.dab_dose, rate)
            };
            selection.push((group, fair_share));
        }
        // Hold one live ring around painted vertices so the brush rim does
        // not truncate free vertices' fairing stencils. Open boundaries stay
        // fixed; newly added ring vertices are not expanded again.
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

        // Smooth changes shape. Tangential motion belongs to live remesh;
        // the common layer guard decides which field is safe to write.
        let travel_scale = SMOOTH_STROKE_TRAVEL_SHARE * feature_size_mm;
        let mut rim_bound_weight: crate::hash::FxHashMap<u32, f64> =
            crate::hash::FxHashMap::default();
        for &(group, weight) in &weighted {
            rim_bound_weight.entry(group).or_insert(weight.clamp(0.0, 1.0));
        }
        let mut proposals = std::mem::take(&mut self.proposals);
        proposals.clear();
        for &(group, target) in &targets {
            let here = self.group_v(group);
            let normal = self.group_n(group).normalize_or_zero();
            let target = if normal.length_squared() <= 1e-24 || self.is_crease(group, here, normal)
            {
                target
            } else {
                here + normal * (target - here).dot(normal)
            };
            // Near the rim the falloff shrinks the bound; past it the group is
            // inert for this stroke.
            let weight = rim_bound_weight.get(&group).copied().unwrap_or(1.0);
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
        self.commit_even_layer(&proposals, BrushMode::Smooth);
        // Charge only committed motion, measured against the per-dab snapshot.
        for &(group, _) in &proposals {
            let moved = (self.group_v(group) - self.pre_group(group)).length();
            if let Some(slot) = self.smooth_stroke_travel.get_mut(group as usize) {
                *slot += moved as f32;
            }
        }
        self.proposals = proposals;
        self.weights = weighted;
    }

    /// Whether the surface bends off the tangent plane at `group` by more than
    /// `CREASE_OFFSET_RATIO`. On a smooth patch the normal projection drops the
    /// Laplacian's sliding in-plane part, which keeps a flat patch from drifting.
    /// At a crease it drops a rim's descent, leaving a scan-marker post standing
    /// over a well. A crease is shape, so it moves in full.
    fn is_crease(&self, group: u32, here: DVec3, normal: DVec3) -> bool {
        self.topology.neighbors(group).iter().any(|&neighbor| {
            let offset = self.group_v(neighbor) - here;
            let distance = offset.length();
            distance > 0.0 && offset.dot(normal).abs() > CREASE_OFFSET_RATIO * distance
        })
    }
}
