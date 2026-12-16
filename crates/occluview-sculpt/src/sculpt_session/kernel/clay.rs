//! Clay (Deposit and Erode) and Flatten solvers and the shape-preserve skirt they share.
//! Region build and weights live in `super`, budgets in `remesh`, guards in
//! `sculpt_session::guards`.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use glam::DVec3;

use super::dose::{compounded_share, layer_depth_mm};
use crate::hash::FxHashMap;
use crate::sculpt_session::sheet::smoothstep;
use crate::sculpt_session::{BrushMode, Dab, SculptSession, SurfacePoint};

/// Outer share of the brush radius over which the clay denoise weight fades to zero.
const AUTOSMOOTH_RIM_SHARE: f64 = 0.35;

const CLAY_AUTOSMOOTH_PASSES: usize = 2;

/// Taubin filter factor from G. Taubin, "A signal processing approach to fair
/// surface design", SIGGRAPH 1995, pp. 351-358.
const TAUBIN_LAMBDA: f64 = 0.36;

/// Second Taubin filter factor from G. Taubin, "A signal processing approach to
/// fair surface design", SIGGRAPH 1995, pp. 351-358.
const TAUBIN_MU: f64 = -0.38;

/// Squared push-axis length floor, dimensionless; below it the sheet axis is undefined.
const MIN_PUSH_AXIS_LENGTH_SQUARED: f64 = 1e-24;

/// Dimensionless floor for the footprint weight sum and its plane axis length.
const MIN_FOOTPRINT_NORM: f64 = 1e-12;

/// Minimum displacement in mm before a clay or flatten proposal is kept.
const MIN_PROPOSAL_MOVE_MM: f64 = 1e-15;

/// Knife displacement gain relative to ball and cylinder tips, dimensionless.
const KNIFE_TIP_GAIN: f64 = 2.0;

struct LiveGroupSurface<'s> {
    session: &'s SculptSession,
}

struct ClayPass<'a> {
    dab: &'a Dab,
    facing: f64,
    direction: f64,
    amplitude: f64,
    peak_weight: f64,
}

impl ClayPass<'_> {
    fn erode(&self) -> bool {
        self.direction < 0.0
    }

    fn mode(&self) -> BrushMode {
        if self.erode() {
            BrushMode::Erode
        } else {
            BrushMode::Deposit
        }
    }
}

impl crate::FlattenSurface for LiveGroupSurface<'_> {
    fn flatten_position(&self, vertex: u32) -> DVec3 {
        self.session.group_v(vertex)
    }
}

impl crate::KnotSurface for LiveGroupSurface<'_> {
    fn knot_position(&self, vertex: u32) -> DVec3 {
        self.session.group_v(vertex)
    }
    fn knot_normal(&self, vertex: u32) -> DVec3 {
        self.session.group_n(vertex)
    }
    fn knot_neighbors(&self, vertex: u32) -> &[u32] {
        self.session.topology.neighbors(vertex)
    }
}

#[derive(Clone, Copy)]
struct SkirtFrontier {
    /// `(dist.to_bits(), group)`; `dist` is non-negative, so the bits order like the value.
    order: (u64, u32),
    dist: f64,
    inherited: f64,
}

impl PartialEq for SkirtFrontier {
    fn eq(&self, other: &Self) -> bool {
        self.order == other.order
    }
}

impl Eq for SkirtFrontier {}

impl PartialOrd for SkirtFrontier {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SkirtFrontier {
    fn cmp(&self, other: &Self) -> Ordering {
        self.order.cmp(&other.order)
    }
}

impl SculptSession {
    /// Snapshot `groups` for change detection and rollback unless this dab already stamped them.
    fn snapshot_groups(&mut self, groups: &[(u32, DVec3)]) {
        for &(group, _) in groups {
            if self.snapshot_stamp[group as usize] != self.snapshot_generation {
                let p = self.group_v(group);
                self.pre_pos[group as usize] = [p.x as f32, p.y as f32, p.z as f32];
                self.snapshot_stamp[group as usize] = self.snapshot_generation;
                self.dab_groups.push(group);
            }
        }
    }

    /// Shape-preserve skirt: smoothstep falloff over the preserve rings, inherited
    /// along the shortest path.
    fn extend_preserve_skirt(&mut self, weighted: &mut Vec<(u32, f64)>, radius: f64) {
        if !self.preserve_skirt_enabled() || weighted.is_empty() || !(radius > 0.0) {
            return;
        }
        let rings = crate::DEFAULT_PRESERVE_RINGS;
        let reach = 0.75 * radius;
        // Settle at pop time: shorter paths re-push, stale entries are skipped.
        let mut frontier: BinaryHeap<std::cmp::Reverse<SkirtFrontier>> =
            BinaryHeap::with_capacity(weighted.len() * 2);
        let mut best: FxHashMap<u32, f64> = FxHashMap::default();
        best.reserve(weighted.len() * 2);
        let mut slots: FxHashMap<u32, usize> = weighted
            .iter()
            .enumerate()
            .map(|(slot, &(group, _))| (group, slot))
            .collect();
        for &(group, weight) in weighted.iter() {
            best.insert(group, 0.0);
            if weight.is_finite() {
                frontier.push(std::cmp::Reverse(SkirtFrontier {
                    order: (0u64, group),
                    dist: 0.0,
                    inherited: weight,
                }));
            }
        }
        while let Some(std::cmp::Reverse(entry)) = frontier.pop() {
            let group = (entry.order).1;
            let dist = entry.dist;
            let inherited = entry.inherited;
            if best.get(&group).is_some_and(|&d| dist > d) {
                continue;
            }
            let here = self.group_v(group);
            for &neighbor in self.topology.neighbors(group) {
                let step = (self.group_v(neighbor) - here).length();
                if !step.is_finite() {
                    continue;
                }
                let ndist = dist + step;
                if !(ndist <= reach) {
                    continue;
                }
                let share = (1.0
                    - crate::preserve_alpha(((ndist / reach) * rings as f64) as u32, rings))
                    * inherited;
                if !(share > 0.0) {
                    continue;
                }
                if best.get(&neighbor).is_some_and(|&d| ndist >= d) {
                    continue;
                }
                // An unassigned neighbor inherits its parent's axis instead of the spine axis.
                if self.sheet_axis_mark[neighbor as usize] != self.sheet_axis_epoch {
                    self.sheet_axis[neighbor as usize] = self
                        .sheet_axis_of(group)
                        .to_array()
                        .map(|component| component as f32);
                    self.sheet_axis_mark[neighbor as usize] = self.sheet_axis_epoch;
                }
                let sheet = self.sheet_share(neighbor);
                if sheet > 0.0 {
                    if let Some(&slot) = slots.get(&neighbor) {
                        weighted[slot].1 = share * sheet;
                    } else {
                        slots.insert(neighbor, weighted.len());
                        weighted.push((neighbor, share * sheet));
                    }
                }
                best.insert(neighbor, ndist);
                frontier.push(std::cmp::Reverse(SkirtFrontier {
                    order: (ndist.to_bits(), neighbor),
                    dist: ndist,
                    inherited: share,
                }));
            }
        }
    }

    /// Deposit/Erode moves each group along its transported sheet axis; Taubin
    /// filters the displacement except at the knife tip; `direction` +1 deposits,
    /// -1 erodes.
    pub(super) fn dab_clay(
        &mut self,
        dab: &Dab,
        region: &[SurfacePoint],
        facing: f64,
        direction: f64,
    ) {
        let strength = dab.strength.clamp(0.0, 1.0);
        let mut weighted = std::mem::take(&mut self.weights);
        Self::weigh_region_into(region, &mut weighted, |point| self.weight(point, dab));
        self.extend_preserve_skirt(&mut weighted, dab.radius);
        // Negated comparison rejects NaN as well as zero, so a non-finite dose applies no clay.
        if !(self.dab_dose > 0.0) {
            self.weights = weighted;
            return;
        }
        let peak_weight = weighted.iter().map(|&(_, w)| w).fold(0.0f64, f64::max);
        let amplitude = layer_depth_mm(dab.radius, strength) * self.dab_dose;
        if amplitude <= 0.0 {
            self.weights = weighted;
            return;
        }
        let erode = direction < 0.0;
        if erode {
            self.wall_facing = Some(facing);
        }
        let pass = ClayPass {
            dab,
            facing,
            direction,
            amplitude,
            peak_weight,
        };
        let mut proposals = std::mem::take(&mut self.proposals);
        proposals.clear();
        self.build_clay_proposals(&pass, &weighted, &mut proposals);
        self.snapshot_groups(&proposals);
        // Post-smoothing would erase the knife's depth, so the knife skips denoise.
        if self.brush_tip.is_knife() {
            self.commit_knife_clay(&pass, &mut proposals);
            self.proposals = proposals;
            self.weights = weighted;
            return;
        }
        self.denoise_clay(&pass, region, &mut weighted, &mut proposals);
        self.proposals = proposals;
        self.weights = weighted;
    }

    fn tip_gain(&self) -> f64 {
        if self.brush_tip.is_knife() {
            KNIFE_TIP_GAIN
        } else {
            1.0
        }
    }

    fn build_clay_proposals(
        &mut self,
        pass: &ClayPass<'_>,
        weighted: &[(u32, f64)],
        proposals: &mut Vec<(u32, DVec3)>,
    ) {
        let tip_gain = self.tip_gain();
        let knife = self.brush_tip.is_knife();
        for &(group, weight) in weighted {
            let here = self.group_v(group);
            let push = self.sheet_push(group, pass.facing);
            if push.length_squared() <= MIN_PUSH_AXIS_LENGTH_SQUARED {
                continue;
            }
            let target = here + (push * (pass.direction * weight * pass.amplitude * tip_gain));
            let clamped = if knife {
                let share = crate::clamp_dab_displacement(
                    &LiveGroupSurface { session: &*self },
                    group,
                    1.0,
                    target - here,
                );
                self.clamp_step_at(group, here, here + share)
            } else {
                // A per-vertex clamp would tilt the common axis; the face guard bounds the field.
                target
            };
            if (clamped - here).length() > MIN_PROPOSAL_MOVE_MM {
                proposals.push((group, clamped));
            }
        }
    }

    fn commit_knife_clay(&mut self, pass: &ClayPass<'_>, proposals: &mut [(u32, DVec3)]) {
        if pass.erode() {
            for (group, target) in proposals.iter_mut() {
                *target = self.guard_remove_wall(*group, self.group_v(*group), *target);
            }
        }
        self.commit_even_layer(proposals, pass.mode());
    }

    fn denoise_clay(
        &mut self,
        clay: &ClayPass<'_>,
        region: &[SurfacePoint],
        weighted: &mut Vec<(u32, f64)>,
        proposals: &mut Vec<(u32, DVec3)>,
    ) {
        weighted.clear();
        Self::weigh_region_into(region, weighted, |point| {
            // The denoise plateau stays radial (ball) whatever the tip.
            let f = crate::ball_weight(point.distance, clay.dab.radius);
            if f <= 0.0 {
                return 0.0;
            }
            // `ball_weight` is the squared ramp; sqrt restores the linear share.
            let t = f.sqrt();
            smoothstep(AUTOSMOOTH_RIM_SHARE, t) * self.sheet_share(point.group)
        });
        let mut amount = std::mem::take(&mut self.denoise_amount);
        for index in 0..self.dab_groups.len() {
            amount[self.dab_groups[index] as usize] = 0.0;
        }
        for &(group, target) in proposals.iter() {
            amount[group as usize] = (target - self.pre_group(group))
                .dot(self.sheet_push(group, clay.facing))
                * clay.direction;
        }
        // Denoise clamps the amount to `0..=dose_cap`, keeping it non-negative.
        let dose_cap = clay.amplitude * self.tip_gain() * clay.peak_weight;
        let mut pass = std::mem::take(&mut self.denoise_pass);
        for _ in 0..CLAY_AUTOSMOOTH_PASSES {
            for factor in [TAUBIN_LAMBDA, TAUBIN_MU] {
                pass.clear();
                for &(group, weight) in weighted.iter() {
                    let ring = self.topology.neighbors(group);
                    if ring.len() < 2 {
                        continue;
                    }
                    let mut mean = 0.0;
                    for &neighbor in ring {
                        if self.snapshot_stamp[neighbor as usize] == self.snapshot_generation {
                            mean += amount[neighbor as usize];
                        }
                    }
                    mean /= ring.len() as f64;
                    let here = amount[group as usize];
                    let t = (factor * weight).clamp(-1.0, 1.0);
                    let relaxed = here + (mean - here) * t;
                    if (relaxed - here).abs() > MIN_PROPOSAL_MOVE_MM {
                        pass.push((group, relaxed.clamp(0.0, dose_cap)));
                    }
                }
                for &(group, value) in &pass {
                    amount[group as usize] = value;
                }
            }
        }
        // The live mesh still holds pre-dab positions, so the layer guard reads them as origins.
        proposals.clear();
        for index in 0..self.dab_groups.len() {
            let group = self.dab_groups[index];
            let here = self.pre_group(group);
            let mut target = here
                + self.sheet_push(group, clay.facing) * (clay.direction * amount[group as usize]);
            if clay.erode() {
                target = self.guard_remove_wall(group, here, target);
            }
            if (target - here).length() > MIN_PROPOSAL_MOVE_MM {
                proposals.push((group, target));
            }
        }
        self.denoise_amount = amount;
        self.denoise_pass = pass;
        self.commit_even_layer(proposals, clay.mode());
    }

    /// Level the weighted footprint toward its centroid plane along the footprint axis.
    pub(super) fn dab_flatten(&mut self, dab: &Dab, region: &[SurfacePoint]) {
        let strength = dab.strength.clamp(0.0, 1.0);
        let mut weighted = std::mem::take(&mut self.weights);
        Self::weigh_region_into(region, &mut weighted, |point| self.weight(point, dab));
        self.extend_preserve_skirt(&mut weighted, dab.radius);
        let mut centroid = DVec3::ZERO;
        let mut total = 0.0f64;
        for &(group, weight) in &weighted {
            centroid += self.group_v(group) * weight;
            total += weight;
        }
        let normal = self.footprint_axis(&weighted);
        if total <= MIN_FOOTPRINT_NORM || normal.length() <= MIN_FOOTPRINT_NORM {
            self.weights = weighted;
            return;
        }
        let point = centroid * (1.0 / total);
        let mut proposals = std::mem::take(&mut self.proposals);
        proposals.clear();
        // The displacement and clamp loops read pre-dab positions; writes happen afterwards.
        let displacements: Vec<(u32, DVec3)> = {
            let surface = LiveGroupSurface { session: &*self };
            let mut out = Vec::with_capacity(weighted.len());
            for &(group, weight) in &weighted {
                let share = if strength > 0.0 {
                    compounded_share(weight * self.dab_dose, strength) / strength
                } else {
                    0.0
                };
                let displacement = crate::flatten_displacement(
                    &surface,
                    group,
                    share,
                    strength,
                    crate::FlattenPlane { point, normal },
                );
                let displacement =
                    crate::clamp_dab_displacement(&surface, group, 1.0, displacement);
                out.push((group, displacement));
            }
            out
        };
        for (group, displacement) in displacements {
            let here = self.group_v(group);
            let target = self.clamp_step_at(group, here, here + displacement);
            if (target - here).length() > MIN_PROPOSAL_MOVE_MM {
                proposals.push((group, target));
            }
        }
        // Skirt proposals can lie outside the ray footprint; snapshot them before writing.
        self.snapshot_groups(&proposals);
        for &(group, target) in &proposals {
            self.write_group_position(group, target);
        }
        self.proposals = proposals;
        self.weights = weighted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_skirt_keeps_one_weight_for_a_shorter_rediscovered_path() {
        let mut session = SculptSession::new(
            vec![-2.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0],
            vec![0, 1, 2],
        )
        .expect("valid mesh fixture");
        session.set_preserve_skirt(true);
        let mut weighted = vec![(0, 1.0), (1, 1.0)];
        session.extend_preserve_skirt(&mut weighted, 4.0);
        assert_eq!(weighted.len(), 3, "a group must receive exactly one weight");
        assert_eq!(weighted[0], (0, 1.0));
        assert_eq!(weighted[1], (1, 1.0));
        assert_eq!(weighted[2].0, 2);
        assert!((weighted[2].1 - 20.0 / 27.0).abs() < 1e-12);
    }
}
