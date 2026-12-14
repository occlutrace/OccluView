//! Relax: two-pass normal-only smoothing for the Relax brush mode.

use super::*;
use crate::hash::FxHashMap;

/// Pass gain of the two-pass relaxation; the second pass negates it.
const RELAX_LAMBDA: f64 = 0.5;

/// One pass of the two-pass relaxation: the vertex's start point, the two maps
/// consulted for neighbor positions, and the pass gain.
struct RelaxStencil<'a> {
    gain: f64,
    here: DVec3,
    primary: &'a FxHashMap<u32, DVec3>,
    fallback: &'a FxHashMap<u32, DVec3>,
}

impl SculptSession {
    /// Relax one dab: a positive and a negative normal-only pass over the weighted
    /// region, then commit the targets through `commit_even_layer`.
    pub(super) fn dab_relax(&mut self, dab: &Dab, region: &[SurfacePoint]) {
        let mut weighted = std::mem::take(&mut self.weights);
        Self::weigh_region_into(region, &mut weighted, |point| self.weight(point, dab));
        let rate = smooth_rate(dab.strength);
        self.live_kin.gain = (rate * self.dab_dose) as f32;
        self.live_kin.weighted = weighted.len() as u32;
        self.live_kin.cx = dab.center.x as f32;
        self.live_kin.cy = dab.center.y as f32;
        self.live_kin.cz = dab.center.z as f32;
        if weighted.is_empty() || !(rate > 0.0) || !(self.dab_dose > 0.0) {
            self.weights = weighted;
            return;
        }

        let mut start_positions: FxHashMap<u32, DVec3> = FxHashMap::default();
        let mut shares: Vec<(u32, f64, DVec3)> = Vec::with_capacity(weighted.len());
        for &(group, weight) in &weighted {
            if !self.group_is_live(group) || self.group_is_boundary(group) {
                continue;
            }
            let normal = self.group_n(group).normalize_or_zero();
            if normal.length_squared() <= 1e-24 {
                continue;
            }
            let share = compounded_share(weight * self.dab_dose, rate);
            if !(share > 0.0) {
                continue;
            }
            start_positions.insert(group, self.group_v(group));
            shares.push((group, share, normal));
        }
        let no_overrides: FxHashMap<u32, DVec3> = FxHashMap::default();
        let mut pulled: FxHashMap<u32, DVec3> = FxHashMap::default();
        for &(group, _, normal) in &shares {
            let start = start_positions[&group];
            let pass = RelaxStencil {
                gain: RELAX_LAMBDA,
                here: start,
                primary: &start_positions,
                fallback: &no_overrides,
            };
            if let Some(next) = self.relax_pass(group, normal, pass) {
                pulled.insert(group, next);
            }
        }

        let mut proposals = std::mem::take(&mut self.proposals);
        proposals.clear();
        for &(group, share, normal) in &shares {
            let here = start_positions[&group];
            let lifted = pulled.get(&group).copied().unwrap_or(here);
            let pass = RelaxStencil {
                gain: -RELAX_LAMBDA,
                here: lifted,
                primary: &pulled,
                fallback: &start_positions,
            };
            let pushed = self.relax_pass(group, normal, pass).unwrap_or(lifted);
            let target = here + (pushed - here) * share;
            if (target - here).length() > 1e-15 {
                proposals.push((group, target));
            }
        }
        self.live_kin.proposals = proposals.len() as u32;
        self.commit_even_layer(&proposals, BrushMode::Relax);
        self.proposals = proposals;
        self.weights = weighted;
    }

    /// One smoothing pass along `normal`; neighbors come from the stencil maps, then the live surface.
    fn relax_pass(&self, group: u32, normal: DVec3, pass: RelaxStencil<'_>) -> Option<DVec3> {
        let mut mean = DVec3::ZERO;
        let mut count = 0usize;
        for &neighbor in self.topology.neighbors(group) {
            if !self.group_is_live(neighbor) {
                continue;
            }
            let position = pass
                .primary
                .get(&neighbor)
                .or_else(|| pass.fallback.get(&neighbor))
                .copied()
                .unwrap_or_else(|| self.group_v(neighbor));
            mean += position;
            count += 1;
        }
        if count < 2 {
            return None;
        }
        let along = (mean / count as f64 - pass.here).dot(normal);
        Some(pass.here + normal * (along * pass.gain))
    }
}
