use super::*;

/// Largest displacement step as a fraction of the group's inversion bound: the
/// smallest altitude from the group to the opposite edge of its incident
/// triangles. A full altitude can reach that edge line; the 0.5 share keeps one
/// dab to half of it, so thin triangles get a proportionally smaller step.
const MAX_STEP_SHARE_OF_ALTITUDE: f64 = 0.5;

impl SculptSession {
    /// How far each group may travel before inverting one of its incident
    /// triangles, in millimetres: the smallest altitude from the group to the
    /// opposite edge of the triangle, `2A / |pq|`. Uncapped so the caller
    /// applies [`MAX_STEP_SHARE_OF_ALTITUDE`]; 1 mm when the group has no
    /// incident triangle.
    pub(in crate::sculpt_session) fn compute_step_budgets_mm(&self) -> Vec<f32> {
        (0..self.topology.group_count() as u32)
            .map(|group| self.step_budget_mm_for(group) as f32)
            .collect()
    }

    /// Smallest altitude from `group` to the opposite edge, or 1 mm with no
    /// triangle.
    pub(super) fn step_budget_mm_for(&self, group: u32) -> f64 {
        let here = self.group_v(group);
        let mut smallest = f64::MAX;
        for &triangle in self.topology.incident_triangles(group) {
            let Some(corners) = self.topology.triangle(triangle) else {
                continue;
            };
            // The edge opposite `group`: the two corners that are not it.
            let mut opposite = [DVec3::ZERO; 2];
            let mut count = 0;
            for &corner in &corners {
                if corner != group {
                    if count < 2 {
                        opposite[count] = self.group_v(corner);
                    }
                    count += 1;
                }
            }
            if count != 2 {
                // A welded triangle naming this group twice has no such edge.
                continue;
            }
            let base = opposite[1] - opposite[0];
            let base_length = base.length();
            if !base_length.is_finite() || base_length <= 1e-12 {
                continue;
            }
            let area2 = (opposite[0] - here).cross(opposite[1] - here).length();
            let altitude = area2 / base_length;
            if altitude.is_finite() && altitude > 0.0 {
                smallest = smallest.min(altitude);
            }
        }
        if smallest == f64::MAX {
            return 1.0;
        }
        smallest
    }

    /// Shortest incident edge in millimetres, capped at 1 mm; 1 mm when the
    /// group has no neighbour. Seeds a split child's step budget.
    pub(in crate::sculpt_session) fn shortest_incident_edge(&self, group: u32) -> f64 {
        let here = self.group_v(group);
        let mut shortest = f64::MAX;
        for &neighbor in self.topology.neighbors(group) {
            let length = (self.group_v(neighbor) - here).length();
            if length.is_finite() && length > 0.0 {
                shortest = shortest.min(length);
            }
        }
        if shortest == f64::MAX {
            return 1.0;
        }
        shortest.min(1.0)
    }

    /// Recompute budgets for `scope` from current positions, ratcheting upward
    /// only: stretching permits a larger step, while subdivision or compression
    /// never lowers the stored budget. The per-vertex clamp and rollback guard
    /// still check live geometry.
    pub(in crate::sculpt_session) fn refresh_step_budget(&mut self, scope: &[u32]) {
        // Callers pass the deduplicated changed groups plus their one-ring.
        #[cfg(feature = "parallel")]
        if scope.len() >= PAR_FLOOR {
            // Each group recomputes from live positions and writes only its
            // own slot, so any worker count collects the identical sequence.
            use rayon::prelude::*;
            let mut computed = std::mem::take(&mut self.budget_scratch);
            computed.resize(scope.len(), 0.0);
            computed
                .par_iter_mut()
                .zip(scope.par_iter())
                .for_each(|(slot, &group)| {
                    *slot = self.step_budget_mm_for(group) as f32;
                });
            for (&group, &recomputed) in scope.iter().zip(&computed) {
                if recomputed > self.step_budget[group as usize] {
                    self.step_budget[group as usize] = recomputed;
                }
            }
            self.budget_scratch = computed;
            return;
        }
        for &group in scope {
            let recomputed = self.step_budget_mm_for(group) as f32;
            if recomputed > self.step_budget[group as usize] {
                self.step_budget[group as usize] = recomputed;
            }
        }
    }

    pub(in crate::sculpt_session) fn clamp_step_at(&self, group: u32, here: DVec3, proposed: DVec3) -> DVec3 {
        self.clamp_step_scaled(group, here, proposed, 1.0)
    }

    /// Per-group triangle-altitude displacement bound for operators that clamp
    /// per vertex. The swept remesher scales its own work budget separately;
    /// Smooth and Relax do not use this as a dose limit.
    pub(super) fn step_limit_mm(&self, group: u32, dabs: f64) -> f64 {
        self.step_budget[group as usize] as f64 * MAX_STEP_SHARE_OF_ALTITUDE * dabs.max(1.0)
    }

    /// Clamp a displacement to the per-group triangle-altitude bound scaled for
    /// `dabs`, then preserve current one-ring clearance. Operators that clamp
    /// per vertex use it: Knife, Flatten and remesh relocation. Smooth and Relax
    /// do not.
    pub(super) fn clamp_step_scaled(
        &self,
        group: u32,
        here: DVec3,
        proposed: DVec3,
        dabs: f64,
    ) -> DVec3 {
        let step = proposed - here;
        let budget = self.step_limit_mm(group, dabs);
        if !budget.is_finite() || budget <= 0.0 {
            diag::bump(|diag| diag.clamp_zero += 1);
            return here;
        }
        let length = step.length();
        let clamped = if length <= budget || length <= 1e-12 {
            proposed
        } else {
            diag::bump(|diag| diag.clamp_truncated += 1);
            here + (step * (budget / length))
        };
        self.hold_neighbour_distance(group, here, clamped)
    }

    /// Shorten the segment at its first neighbour-clearance contact. The result
    /// stays on the `here -> proposed` ray and never exceeds the requested step.
    fn hold_neighbour_distance(&self, group: u32, here: DVec3, proposed: DVec3) -> DVec3 {
        let step = proposed - here;
        let length_squared = step.dot(step);
        if length_squared <= 1e-24 {
            return here;
        }
        let mut fraction = 1.0f64;
        for &neighbor in self.topology.neighbors(group) {
            let away = here - self.group_v(neighbor);
            let approach = away.dot(step);
            if approach >= 0.0 {
                continue;
            }
            let clearance = away.dot(away)
                * (1.0 - MIN_NEIGHBOUR_APPROACH_SHARE * MIN_NEIGHBOUR_APPROACH_SHARE);
            let discriminant = approach * approach - length_squared * clearance;
            if discriminant > 0.0 {
                // This equivalent root avoids subtracting nearly equal values.
                let contact = clearance / (-approach + discriminant.sqrt());
                fraction = fraction.min(contact.clamp(0.0, 1.0));
            }
        }
        here + step * fraction
    }
}
