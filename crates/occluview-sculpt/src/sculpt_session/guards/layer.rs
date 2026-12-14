use glam::DVec3;

use super::triangle::TriangleMeasure;
use super::*;

/// Maximum rollback retry waves before the fallback restores every proposal.
const MAX_ROLLBACK_WAVES: usize = 24;

impl SculptSession {
    /// Fill `out` with the distinct faces incident to `groups`.
    fn touched_triangles(&mut self, groups: &[u32], out: &mut Vec<u32>) {
        out.clear();
        let epoch = self.next_tri_stamp();
        for &group in groups {
            for &triangle in self.topology.incident_triangles(group) {
                if self.tri_marks[triangle as usize] != epoch {
                    self.tri_marks[triangle as usize] = epoch;
                    out.push(triangle);
                }
            }
        }
    }

    /// Fill `out` with the faces in `triangles` that fail the safety test for `mode`.
    fn unsafe_triangles(
        &self,
        triangles: &[u32],
        mode: BrushMode,
        out: &mut Vec<u32>,
    ) {
        out.clear();
        #[cfg(feature = "parallel")]
        if triangles.len() >= PAR_FLOOR {
            use rayon::prelude::*;
            out.resize(triangles.len(), 0);
            out.par_iter_mut()
                .zip(triangles.par_iter())
                .for_each(|(flag, &triangle)| {
                    *flag = u32::from(self.layer_triangle_is_unsafe(triangle, mode));
                });
            let mut unsafe_count = 0;
            for (index, &triangle) in triangles.iter().enumerate() {
                if out[index] != 0 {
                    out[unsafe_count] = triangle;
                    unsafe_count += 1;
                }
            }
            out.truncate(unsafe_count);
            return;
        }
        out.extend(
            triangles
                .iter()
                .copied()
                .filter(|&triangle| self.layer_triangle_is_unsafe(triangle, mode)),
        );
    }

    /// Fill `out` with the corners of `triangle` present in the pre-dab snapshot.
    fn snapshot_controls(&self, triangle: u32, out: &mut Vec<u32>) {
        out.clear();
        let Some(corners) = self.topology.triangle(triangle) else {
            return;
        };
        for group in corners {
            if self.snapshot_stamp[group as usize] == self.snapshot_generation {
                out.push(group);
            }
        }
    }

    /// Propagate rollback caps from `seeds` across snapshot neighbors: a neighbor
    /// is capped at its parent's factor plus `ROLLBACK_FACTOR_STEP`, at most 1.
    fn taper_layer_factors(&mut self, seeds: &[u32]) {
        const ROLLBACK_FACTOR_STEP: f32 = 0.125;

        self.rollback_epoch = self.rollback_epoch.wrapping_add(1);
        if self.rollback_epoch == 0 {
            self.rollback_marks.fill(0);
            self.rollback_epoch = 1;
        }
        let epoch = self.rollback_epoch;
        let mut queue = Vec::with_capacity(seeds.len());
        for &group in seeds {
            if self.rollback_marks[group as usize] != epoch {
                self.rollback_marks[group as usize] = epoch;
                queue.push(group);
            }
        }
        let mut cursor = 0;
        while cursor < queue.len() {
            let group = queue[cursor];
            cursor += 1;
            // Marks mean queued, not visited.
            self.rollback_marks[group as usize] = 0;
            let ceiling = (self.rollback_factor[group as usize] + ROLLBACK_FACTOR_STEP).min(1.0);
            for &neighbor in self.topology.neighbors(group) {
                if self.snapshot_stamp[neighbor as usize] != self.snapshot_generation
                    || self.rollback_factor[neighbor as usize] <= ceiling
                {
                    continue;
                }
                self.rollback_factor[neighbor as usize] = ceiling;
                if self.rollback_marks[neighbor as usize] != epoch {
                    self.rollback_marks[neighbor as usize] = epoch;
                    queue.push(neighbor);
                }
            }
        }
    }

    /// Whether moved `triangle` fails the safety rules for `mode`; a missing face
    /// or one whose three corners kept their coordinates is safe.
    fn layer_triangle_is_unsafe(&self, triangle: u32, mode: BrushMode) -> bool {
        let Some(corners) = self.topology.triangle(triangle) else {
            return false;
        };
        let pre = TriangleMeasure::new(corners.map(|group| self.pre_group(group)));
        let now = TriangleMeasure::new(corners.map(|group| self.group_v(group)));
        if (0..3).all(|corner| {
            let a = pre.points[corner];
            let b = now.points[corner];
            a.x == b.x && a.y == b.y && a.z == b.z
        }) {
            return false;
        }
        if !now.double_area.is_finite() || Self::triangle_flipped(pre, now) {
            return true;
        }

        let tolerance = area_roundoff_mm2(pre, now);
        match mode {
            BrushMode::Smooth | BrushMode::Relax => {
                !Self::triangle_editable_after_move_measured(pre, now)
            }
            BrushMode::Deposit => {
                // Growth may elongate triangles until the remesh; keep winding and paintable area.
                let reference =
                    TriangleMeasure::new(corners.map(|group| self.reference_group_v(group)));
                if now.double_area + tolerance
                    < (reference.double_area * MIN_SESSION_AREA_RATIO).min(pre.double_area)
                {
                    return true;
                }
                now.double_area + 1e-18 < LIVE_PAINTABLE_AREA
                    && now.double_area + 1e-18 < pre.double_area
            }
            BrushMode::Erode => {
                let reference =
                    TriangleMeasure::new(corners.map(|group| self.reference_group_v(group)));
                if !Self::triangle_editable_after_move_measured(pre, now)
                    || (Self::triangle_shape_is_safe_measured(reference, pre)
                        && !Self::triangle_shape_is_safe_measured(reference, now))
                    || now.double_area + tolerance
                        < (reference.double_area * MIN_SESSION_AREA_RATIO).min(pre.double_area)
                {
                    return true;
                }
                false
            }
            BrushMode::Flatten => {
                // Flatten bypasses this path; fail closed if it is ever routed here.
                debug_assert!(false, "Flatten bypasses commit_even_layer");
                true
            }
        }
    }

    /// Commit `proposals` as full-dose `(group, target)` positions in millimeters;
    /// unsafe corners back off through an edge-continuous taper, and after the
    /// wave cap the proposals return to their pre-dab positions.
    pub(in crate::sculpt_session) fn commit_even_layer(
        &mut self,
        proposals: &[(u32, DVec3)],
        mode: BrushMode,
    ) {
        if proposals.is_empty() {
            return;
        }
        let mut origins = std::mem::take(&mut self.layer_origins);
        origins.clear();
        origins.extend(proposals.iter().map(|&(group, _)| self.group_v(group)));
        let mut groups = std::mem::take(&mut self.layer_groups);
        groups.clear();
        groups.extend(proposals.iter().map(|&(group, _)| group));
        for &group in &self.dab_groups {
            self.rollback_factor[group as usize] = 0.0;
        }
        for &(group, _) in proposals {
            self.rollback_factor[group as usize] = 1.0;
        }
        let apply = |session: &mut Self| {
            for (index, &(group, target)) in proposals.iter().enumerate() {
                let here = origins[index];
                let factor = session.rollback_factor[group as usize] as f64;
                session.write_group_position(group, here + ((target - here) * factor));
            }
        };
        let mut triangles = std::mem::take(&mut self.layer_triangles);
        self.touched_triangles(&groups, &mut triangles);
        let mut unsafe_triangles = std::mem::take(&mut self.layer_unsafe);
        unsafe_triangles.clear();
        let mut controls = std::mem::take(&mut self.layer_controls);
        controls.clear();
        let mut affected = std::mem::take(&mut self.layer_affected);
        affected.clear();

        apply(self);
        self.unsafe_triangles(&triangles, mode, &mut unsafe_triangles);
        if !unsafe_triangles.is_empty() {
            diag::bump(|diag| diag.rollback_resets += 1);
            for _ in 0..MAX_ROLLBACK_WAVES {
                if unsafe_triangles.is_empty() {
                    break;
                }
                affected.clear();
                for &triangle in &unsafe_triangles {
                    self.snapshot_controls(triangle, &mut controls);
                    for &group in &controls {
                        if self.rollback_factor[group as usize] > 0.0 {
                            self.rollback_factor[group as usize] =
                                if matches!(mode, BrushMode::Smooth | BrushMode::Relax) {
                                    self.rollback_factor[group as usize] * 0.5
                                } else {
                                    0.0
                                };
                            affected.push(group);
                        }
                    }
                }
                if affected.is_empty() {
                    break;
                }
                self.taper_layer_factors(&affected);
                apply(self);
                self.unsafe_triangles(&triangles, mode, &mut unsafe_triangles);
            }
            if !unsafe_triangles.is_empty() {
                for &(group, _) in proposals {
                    self.rollback_factor[group as usize] = 0.0;
                }
                apply(self);
                self.unsafe_triangles(&triangles, mode, &mut unsafe_triangles);
            }
            debug_assert!(
                unsafe_triangles.is_empty(),
                "restoring the dab controls clears every rejecting face"
            );
        }
        self.layer_triangles = triangles;
        self.layer_origins = origins;
        self.layer_groups = groups;
        self.layer_unsafe = unsafe_triangles;
        self.layer_controls = controls;
        self.layer_affected = affected;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taper_caps_snapshot_neighbors_one_step_above_the_seed() {
        let mut session = SculptSession::new(
            vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            vec![0, 1, 2],
        )
        .expect("valid mesh fixture");
        session.snapshot_generation = 1;
        session.snapshot_stamp.fill(1);
        session.rollback_factor = vec![0.0, 1.0, 1.0];
        session.taper_layer_factors(&[0]);
        assert_eq!(session.rollback_factor, vec![0.0, 0.125, 0.125]);
    }
}
