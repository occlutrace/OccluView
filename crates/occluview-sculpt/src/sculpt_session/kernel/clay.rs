//! Clay, flatten and skirt solvers: the dab-shape family beside Smooth.
//!
//! Region build, weights, budgets, walls and undo stay in the parent module.

use super::*;
use crate::hash::FxHashMap;

/// Session surface as the shared flatten and knot adapters see it.
struct LiveGroupSurface<'s> {
    session: &'s SculptSession,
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
/// Dijkstra frontier entry for the preserve skirt, ordered by `order` for determinism.
#[derive(Clone, Copy)]
struct SkirtFrontier {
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
    /// Ctrl shape-preserve skirt: motion continues past the footprint with a
    /// smoothstep falloff over `0.75 * radius` mm. Skirt vertices join `weighted`.
    fn extend_preserve_skirt(&mut self, weighted: &mut Vec<(u32, f64)>, radius: f64) {
        if !self.preserve_skirt || weighted.is_empty() || !(radius > 0.0) {
            return;
        }
        let rings = crate::DEFAULT_PRESERVE_RINGS;
        let reach = 0.75 * radius;
        // Settle at pop time: a shorter path re-pushes, a beaten pop is skipped.
        let mut frontier: BinaryHeap<std::cmp::Reverse<SkirtFrontier>> =
            BinaryHeap::with_capacity(weighted.len() * 2);
        let mut best: FxHashMap<u32, (f64, f64)> = FxHashMap::default();
        best.reserve(weighted.len() * 2);
        let mut slots: FxHashMap<u32, usize> = weighted
            .iter()
            .enumerate()
            .map(|(slot, &(group, _))| (group, slot))
            .collect();
        for &(group, weight) in weighted.iter() {
            // Settle seeds at zero even when non-finite, so the walk cannot
            // reach them from behind; a non-finite seed pushes nothing.
            best.insert(group, (0.0, weight));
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
            if best.get(&group).is_some_and(|&(d, _)| dist > d) {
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
                // Equal paths agree bit for bit, so only a strictly shorter one re-pushes.
                if best.get(&neighbor).is_some_and(|&(d, _)| ndist >= d) {
                    continue;
                }
                // Outside the footprint, borrow the spine axis from the reaching neighbor.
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
                best.insert(neighbor, (ndist, share));
                frontier.push(std::cmp::Reverse(SkirtFrontier {
                    order: (ndist.to_bits(), neighbor),
                    dist: ndist,
                    inherited: share,
                }));
            }
        }
    }

    /// Add/Remove moves along each group's transported sheet axis; Taubin filters
    /// the new displacement, the knife commits without it.
    #[allow(clippy::too_many_lines)]
    pub(super) fn dab_clay(&mut self, dab: &Dab, region: &[SurfacePoint], facing: f64, direction: f64) {
        let strength = dab.strength.clamp(0.0, 1.0);
        let mut weighted = std::mem::take(&mut self.weights);
        Self::weigh_region_into(region, &mut weighted, |point| self.weight(point, dab));
        self.extend_preserve_skirt(&mut weighted, dab.radius);
        if !(self.dab_dose > 0.0) {
            self.weights = weighted;
            return;
        }
        // The densest point bounds the dose denoise may carry.
        let peak_weight = weighted.iter().map(|&(_, w)| w).fold(0.0f64, f64::max);
        let knife = self.brush_tip == TipStamp::Knife;
        let hit_normal = self
            .hit_triangle
            .and_then(|triangle| self.triangle_normal(triangle))
            .unwrap_or(DVec3::ZERO);
        // One call lays its full-dwell share; travel averaging lives in the weights.
        let amplitude = layer_depth_mm(dab.radius, strength) * self.dab_dose;
        if amplitude <= 0.0 {
            self.weights = weighted;
            return;
        }
        // Per-vertex clamp and the layer guard bound the dose; the knife uses `tip_gain` 2.0.
        let tip_gain = match self.brush_tip {
            TipStamp::Knife => 2.0,
            TipStamp::Ball | TipStamp::Cylinder => 1.0,
        };
        let erode = direction < 0.0;
        let mode = if erode {
            BrushMode::Erode
        } else {
            BrushMode::Deposit
        };
        if erode {
            self.wall_facing = Some(facing);
        }
        let mut proposals = std::mem::take(&mut self.proposals);
        proposals.clear();
        let mut sheet_min = 1.0f64;
        let mut sheet_max = 0.0f64;
        let mut sheet_sum = 0.0f64;
        let mut full_share_groups = 0.0f64;
        let mut spread_deg = 0.0f64;
        for &(group, weight) in &weighted {
            let here = self.group_v(group);
            let push = self.sheet_push(group, facing);
            if push.length_squared() <= 1e-24 {
                continue;
            }
            let sheet = self.sheet_share(group);
            sheet_min = sheet_min.min(sheet);
            sheet_max = sheet_max.max(sheet);
            sheet_sum += sheet;
            if sheet >= 1.0 - 1e-12 {
                full_share_groups += 1.0;
            }
            let signed = self.group_n(group) * facing;
            if signed.length() > 1e-12 {
                let aligned = signed
                    .normalize_or_zero()
                    .dot(push.normalize_or_zero())
                    .clamp(-1.0, 1.0);
                spread_deg = spread_deg.max(aligned.acos().to_degrees());
            }
            let target = here + (push * (direction * weight * amplitude * tip_gain));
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
            if (clamped - here).length() > 1e-15 {
                proposals.push((group, clamped));
            }
        }
        let count = weighted.len() as f64;
        let pointer_push = self.pointer_sheet_axis() * facing;
        self.live_kin.local_normal = true;
        self.live_kin.hit_sheet = self.hit_triangle.is_some();
        self.live_kin.nx = pointer_push.x as f32;
        self.live_kin.ny = pointer_push.y as f32;
        self.live_kin.nz = pointer_push.z as f32;
        self.live_kin.facing = facing as f32;
        self.live_kin.amplitude = amplitude as f32;
        self.live_kin.gain = 1.0;
        self.live_kin.weighted = weighted.len() as u32;
        self.live_kin.proposals = proposals.len() as u32;
        self.live_kin.front_min = if count > 0.0 { sheet_min as f32 } else { 0.0 };
        self.live_kin.front_max = sheet_max as f32;
        self.live_kin.front_mean = if count > 0.0 {
            (sheet_sum / count) as f32
        } else {
            0.0
        };
        self.live_kin.toward_frac = if count > 0.0 {
            (full_share_groups / count) as f32
        } else {
            0.0
        };
        self.live_kin.cx = dab.center.x as f32;
        self.live_kin.cy = dab.center.y as f32;
        self.live_kin.cz = dab.center.z as f32;
        self.live_kin.vx = dab.view.x as f32;
        self.live_kin.vy = dab.view.y as f32;
        self.live_kin.vz = dab.view.z as f32;
        self.live_kin.hn_x = hit_normal.x as f32;
        self.live_kin.hn_y = hit_normal.y as f32;
        self.live_kin.hn_z = hit_normal.z as f32;
        self.live_kin.target_mm = RemeshPolicy::standard()
            .target_for_radius(dab.radius)
            .unwrap_or(0.0) as f32;
        self.live_kin.flood_mm = dab.radius as f32;
        self.live_kin.n_spread_deg = self.live_kin.n_spread_deg.max(spread_deg as f32);
        // Skirt proposals can lie outside the ray footprint; snapshot them before any early return.
        for &(group, _) in &proposals {
            if self.snapshot_stamp[group as usize] != self.snapshot_generation {
                let p = self.group_v(group);
                self.pre_pos[group as usize] = [p.x as f32, p.y as f32, p.z as f32];
                self.snapshot_stamp[group as usize] = self.snapshot_generation;
                self.dab_groups.push(group);
            }
        }
        // Post-smoothing would erase the knife's depth, so the knife skips denoise.
        if self.brush_tip == TipStamp::Knife {
            if erode {
                for (group, target) in &mut proposals {
                    *target = self.guard_remove_wall(*group, self.group_v(*group), *target);
                }
            }
            self.commit_even_layer(&proposals, mode);
            self.proposals = proposals;
            self.weights = weighted;
            return;
        }
        // Filter the new layer across the plateau and taper at the rim.
        weighted.clear();
        Self::weigh_region_into(region, &mut weighted, |point| {
            // The denoise plateau stays radial (ball) whatever the tip.
            let f = crate::ball_weight(point.distance, dab.radius);
            if f <= 0.0 {
                return 0.0;
            }
            let t = f.sqrt(); // t = 1 - distance/radius
            smoothstep(AUTOSMOOTH_RIM_SHARE, t) * self.sheet_share(point.group)
        });
        // Denoise the scalar dose along the sheet axis; each pass reads the previous one.
        let mut amount = std::mem::take(&mut self.denoise_amount);
        for index in 0..self.dab_groups.len() {
            amount[self.dab_groups[index] as usize] = 0.0;
        }
        for &(group, target) in &proposals {
            amount[group as usize] =
                (target - self.pre_group(group)).dot(self.sheet_push(group, facing)) * direction;
        }
        // Denoise caps the dose at this dab's budget and never flips its sign.
        let dose_cap = amplitude * tip_gain * peak_weight;
        let mut pass = std::mem::take(&mut self.denoise_pass);
        for _ in 0..CLAY_AUTOSMOOTH_PASSES {
            for factor in [TAUBIN_LAMBDA, TAUBIN_MU] {
                pass.clear();
                for &(group, weight) in &weighted {
                    let ring = self.topology.neighbors(group);
                    if ring.len() < 2 {
                        continue;
                    }
                    let mut mean = 0.0;
                    for &neighbor in ring {
                        mean += amount[neighbor as usize];
                    }
                    mean /= ring.len() as f64;
                    let here = amount[group as usize];
                    let t = (factor * weight).clamp(-1.0, 1.0);
                    let relaxed = here + (mean - here) * t;
                    if (relaxed - here).abs() > 1e-15 {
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
            let mut target =
                here + self.sheet_push(group, facing) * (direction * amount[group as usize]);
            if erode {
                target = self.guard_remove_wall(group, here, target);
            }
            if (target - here).length() > 1e-15 {
                proposals.push((group, target));
            }
        }
        self.denoise_amount = amount;
        self.denoise_pass = pass;
        self.commit_even_layer(&proposals, mode);
        self.proposals = proposals;
        self.weights = weighted;
    }

    /// Flatten (Minus): level the selection toward its own plane along the weighted
    /// sheet axis. No denoise pass follows.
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
        if total <= 1e-12 || normal.length() <= 1e-12 {
            self.weights = weighted;
            return;
        }
        let point = centroid * (1.0 / total);
        // Path-mean weights distribute one interval over the swept segment.
        let mut proposals = std::mem::take(&mut self.proposals);
        proposals.clear();
        // Phase one is read-only: walls and budgets need the session mutable, so they wait.
        let displacements: Vec<(u32, DVec3)> = {
            let surface = LiveGroupSurface { session: &*self };
            let mut out = Vec::with_capacity(weighted.len());
            for &(group, weight) in &weighted {
                // Compound the time share so partial calls reach the same plane fraction.
                let share = if strength > 0.0 {
                    compounded_share(weight * self.dab_dose, strength) / strength
                } else {
                    0.0
                };
                let displacement =
                    crate::flatten_displacement(&surface, group, share, strength, point, normal);
                // Weight 1.0: flatten already applied it.
                let displacement =
                    crate::clamp_dab_displacement(&surface, group, 1.0, displacement);
                out.push((group, displacement));
            }
            out
        };
        for (group, displacement) in displacements {
            let here = self.group_v(group);
            let target = self.clamp_step_at(group, here, here + displacement);
            if (target - here).length() > 1e-15 {
                proposals.push((group, target));
            }
        }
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
