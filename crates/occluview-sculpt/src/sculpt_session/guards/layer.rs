use super::triangle::TriangleMeasure;
use super::*;

impl SculptSession {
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

    /// Keep the local rollback field continuous over the moving footprint: a
    /// constrained corner lowers its neighbours by at most one eighth per welded
    /// edge, so an isolated zero cannot survive between full-dose vertices as the
    /// thin peak the operator sees. The wave stops where a neighbour already
    /// satisfies the ceiling; disconnected and distant safe parts keep full dose.
    fn taper_layer_factors(&mut self, seeds: &[u32]) {
        /// Fall of the rollback field per welded edge; constant across wave
        /// counts.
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
            // Marks mean queued, not visited: a second seed may lower a
            // processed group again.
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

    /// Validate one simultaneous brush field against the surface immediately
    /// before this dab. Deposit may stretch the opening tessellation; Smooth is
    /// bounded by the live face it improves.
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
                // Smooth may change the silhouette; it may not fold, tear or
                // hide a face. The remesh that follows repairs thin faces.
                !Self::triangle_editable_after_move_measured(pre, now)
            }
            BrushMode::Deposit => {
                // Repeated growth may elongate triangles until the remesh, so an
                // opening-mesh quality limit is not an Add limit. Keep winding and
                // paintable area, independent of the current camera.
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
                // Removal compresses the remaining wall. Keep the live
                // non-worsening rule, and the immutable shape floor only while
                // the pre-dab face still satisfies it.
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
                // Unreachable: dab_flatten writes positions directly. Fail closed
                // if Flatten is ever routed through this commit: `debug_assert!` is
                // a no-op in release, so the explicit `true` is the shipped answer.
                debug_assert!(false, "Flatten bypasses commit_even_layer");
                true
            }
        }
    }

    /// Commit one continuous brush field with a local, edge-continuous safety
    /// scale. Unsafe face corners back off together, and the reduction tapers
    /// through their welded neighbours without scaling unrelated regions.
    #[allow(clippy::too_many_lines)]
    pub(in super::super) fn commit_even_layer(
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
        // The whole snapped region participates in continuity, including
        // masked, zero-weight and rim groups; only proposals start at full dose.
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
        if unsafe_triangles.is_empty() {
            self.layer_triangles = triangles;
            self.layer_origins = origins;
            self.layer_groups = groups;
            self.layer_unsafe = unsafe_triangles;
            self.layer_controls = controls;
            self.layer_affected = affected;
            return;
        }

        diag::bump(|diag| diag.rollback_resets += 1);
        // Smooth searches for a smaller legal step by halving a rejected corner;
        // material brushes zero it because their displacement is a hard constraint.
        // The bounded taper and final identity rollback keep the acceptance law.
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
                // No control of the rejecting faces is still moving, so another
                // wave would repeat this one unchanged. Stop and let the
                // commit below decide.
                break;
            }
            self.taper_layer_factors(&affected);
            apply(self);
            self.unsafe_triangles(&triangles, mode, &mut unsafe_triangles);
        }
        if !unsafe_triangles.is_empty() {
            // Waves exhausted with controls still moving: zero every proposal so
            // the rejecting faces return to exact identity.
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
        self.layer_triangles = triangles;
        self.layer_origins = origins;
        self.layer_groups = groups;
        self.layer_unsafe = unsafe_triangles;
        self.layer_controls = controls;
        self.layer_affected = affected;
    }
}

