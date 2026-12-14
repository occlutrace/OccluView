use super::*;

mod commit;

/// State one swap removal leaves in a slot an earlier removal may have rewritten.
struct PredictedRemovalSlot {
    slot: u32,
    corners: [u32; 3],
    origin: u32,
    groups: [u32; 3],
}

/// A validated collapse: survivor, landing point, rewires, swap-deleted faces.
struct CollapsePlan {
    survivor: u32,
    retired: u32,
    survivor_raw: u32,
    retired_raw: u32,
    /// Where the survivor lands: the midpoint, or its pinned position.
    survivor_target: DVec3,
    /// Survivor's material point after the merge; `None` when pinned.
    survivor_material: Option<DVec3>,
    /// `(face, before, after)` for every surviving face that changes a corner.
    rewires: Vec<(u32, [u32; 3], [u32; 3])>,
    removals: Vec<CollapseRemoval>,
}

/// One swap-deleted face removal, captured before any mutation.
struct CollapseRemoval {
    slot: u32,
    last: u32,
    removed_corners: [u32; 3],
    at_removed_origin: u32,
    tail_corners: [u32; 3],
    at_last_origin: u32,
    tail_groups: [u32; 3],
}

/// A collapsing edge after its landing point and survivor are chosen.
struct CollapseSite {
    a: u32,
    b: u32,
    survivor: u32,
    retired: u32,
    survivor_raw: u32,
    retired_raw: u32,
    /// The midpoint, or the survivor's own position when pinned.
    survivor_target: DVec3,
    /// None when the survivor is pinned.
    survivor_material: Option<DVec3>,
}

/// The two faces across a collapsing edge and its opposite corners.
struct CollapseEdge {
    t0: u32,
    t1: u32,
    c: u32,
    d: u32,
    sheet: DVec3,
}

impl SculptSession {
    /// Collapse a short welded edge; a boundary survivor stays pinned.
    #[expect(clippy::too_many_arguments, reason = "the edge, stage limits and journal are separate inputs")]
    fn try_collapse_edge(
        &mut self,
        a: u32,
        b: u32,
        policy: &RemeshPolicy,
        target: f64,
        append_base: u32,
        tolerance: f64,
        journal: &mut TopoJournal,
    ) -> bool {
        let Some(plan) = self.plan_collapse_edge(a, b, policy, target, append_base, tolerance)
        else {
            return false;
        };
        self.commit_collapse_edge(plan, journal)
    }

    /// Collapse admissible footprint edges while the operation budget allows.
    #[expect(clippy::too_many_arguments, reason = "the footprint walk needs the region and every stage limit")]
    pub(in crate::sculpt_session::kernel) fn collapse_footprint(
        &mut self,
        region: &[SurfacePoint],
        policy: &RemeshPolicy,
        target: f64,
        append_base: u32,
        tolerance: f64,
        journal: &mut TopoJournal,
    ) {
        let edges = self.footprint_edges(region, policy.max_candidates_per_dab);
        for (a, b) in edges {
            if !self.topology_operation_open(policy, journal) {
                break;
            }
            if self.try_collapse_edge(a, b, policy, target, append_base, tolerance, journal) {
                self.dab_topo_ops += 1;
            }
        }
    }

    /// Decide whether `(a, b)` may be collapsed and describe how. Reads only.
    #[expect(clippy::too_many_arguments, reason = "the edge, stage limits and append limit are separate inputs")]
    fn plan_collapse_edge(
        &self,
        a: u32,
        b: u32,
        policy: &RemeshPolicy,
        target: f64,
        append_base: u32,
        tolerance: f64,
    ) -> Option<CollapsePlan> {
        if a == b || !(target > 0.0) {
            return None;
        }
        // Length limits only; every surviving face is rechecked for orientation and area below.
        let length = (self.group_v(a) - self.group_v(b)).length();
        if length >= policy.collapse_threshold(target) {
            return None;
        }
        let site = self.plan_collapse_site(a, b)?;
        // No surviving edge may exceed the split threshold, or the next pass would split it again.
        let limit = target * policy.split_hysteresis;
        if !self.collapse_survivors_cover(&site, limit, tolerance) {
            return None;
        }
        let edge = self.collapse_site_faces(&site, append_base)?;
        let rewires = self.plan_collapse_rewires(&site, &edge)?;
        let removals =
            self.plan_removals([edge.t0, edge.t1], append_base, self.live_tris, &rewires)?;
        Some(CollapsePlan {
            survivor: site.survivor,
            retired: site.retired,
            survivor_raw: site.survivor_raw,
            retired_raw: site.retired_raw,
            survivor_target: site.survivor_target,
            survivor_material: site.survivor_material,
            rewires,
            removals,
        })
    }

    /// Choose the survivor, its material point and the landing point for `(a, b)`.
    fn plan_collapse_site(&self, a: u32, b: u32) -> Option<CollapseSite> {
        // A midpoint can lengthen the survivor's other edges; check them at the landing point.
        let mid = stored_position((self.group_v(a) + self.group_v(b)) * 0.5);
        if !mid.is_finite() {
            return None;
        }
        // Keep an endpoint on the open boundary so the boundary stays fixed; the lower
        // group id breaks an unconstrained tie.
        let take_b = if self.group_is_boundary(b) && !self.group_is_boundary(a) {
            true
        } else if self.group_is_boundary(a) && !self.group_is_boundary(b) {
            false
        } else {
            b < a
        };
        let (survivor, retired) = if take_b { (b, a) } else { (a, b) };
        let survivor_raw = self.topology.members(survivor)[0];
        let retired_raw = self.topology.members(retired)[0];
        let survivor_pinned = self.group_is_boundary(survivor);
        let survivor_material = (!survivor_pinned).then(|| {
            (self.reference_group_v(a) + self.reference_group_v(b)) * 0.5
        });
        // The chord midpoint stands in for the surface point; the patch checks below bound the offset.
        let survivor_target = if survivor_pinned {
            self.group_v(survivor)
        } else {
            stored_position(mid)
        };
        Some(CollapseSite {
            a,
            b,
            survivor,
            retired,
            survivor_raw,
            retired_raw,
            survivor_target,
            survivor_material,
        })
    }

    /// Whether the surviving faces cover the patch and every edge from the landing point stays
    /// inside `limit`.
    fn collapse_survivors_cover(&self, site: &CollapseSite, limit: f64, tolerance: f64) -> bool {
        let a = site.a;
        let b = site.b;
        let survivor_target = site.survivor_target;
        // Bound edges from the landing point, which differs for a pinned survivor.
        for &group in &[a, b] {
            for &neighbor in self.topology.neighbors(group) {
                if neighbor == a || neighbor == b {
                    continue;
                }
                if (self.group_v(neighbor) - survivor_target).length() > limit {
                    return false;
                }
            }
        }
        // Surviving faces keep orientation and quality; the fan stays on both stars.
        let Some(before) = self.local_surface(&[a, b]) else {
            return false;
        };
        let mut merged = LocalSurface::new();
        let mut checked: Vec<u32> = Vec::new();
        for &group in &[a, b] {
            for &tri in self.topology.incident_triangles(group) {
                let Some(corners) = self.topology.triangle(tri) else {
                    continue;
                };
                // The two faces spanning this edge are swap-deleted, not survivors.
                if corners.contains(&a) && corners.contains(&b) {
                    continue;
                }
                if checked.contains(&tri) {
                    continue;
                }
                checked.push(tri);
                let mut candidate = [DVec3::ZERO; 3];
                let mut baseline = [DVec3::ZERO; 3];
                for (i, &corner) in corners.iter().enumerate() {
                    candidate[i] = if corner == a || corner == b {
                        survivor_target
                    } else {
                        self.group_v(corner)
                    };
                    baseline[i] = self.group_v(corner);
                }
                if !Self::triangle_final_is_safe(baseline, candidate)
                    || !before.covers(candidate, tolerance, Some(tri))
                    || !merged.push(tri, candidate)
                {
                    return false;
                }
            }
        }
        merged.within(self.group_v(a), tolerance, None)
            && merged.within(self.group_v(b), tolerance, None)
    }

    /// The two faces across the edge and the opposite corners bounding the collapse patch.
    fn collapse_site_faces(&self, site: &CollapseSite, append_base: u32) -> Option<CollapseEdge> {
        let a = site.a;
        let b = site.b;
        for &group in &[a, b] {
            if self.topology.members(group).len() != 1 {
                return None;
            }
        }
        let mut incident = self.topology.edge_triangles(a, b).to_vec();
        incident.extend_from_slice(&self.topology.edge_triangles(b, a));
        incident.sort_unstable();
        incident.dedup();
        if incident.len() != 2 || incident[0] == incident[1] {
            return None;
        }
        let (t0, t1) = (incident[0], incident[1]);
        if t0 >= append_base || t1 >= append_base {
            return None;
        }
        // Orientation reference comes from these two faces, not from the brush.
        let sheet = self.edge_sheet_normal(t0, t1)?;
        let (Some(f0), Some(f1)) = (self.topology.triangle(t0), self.topology.triangle(t1)) else {
            return None;
        };
        let c = *f0.iter().find(|&&g| g != a && g != b)?;
        let d = *f1.iter().find(|&&g| g != a && g != b)?;
        if a == c || a == d || b == c || b == d || c == d {
            return None;
        }
        if !self.group_is_live(c) || !self.group_is_live(d) {
            return None;
        }
        let component = self
            .sheet_component
            .get(a as usize)
            .copied()
            .unwrap_or(u32::MAX);
        for &group in &[b, c, d] {
            if self.sheet_component.get(group as usize).copied() != Some(component) {
                return None;
            }
        }
        let mut common: Vec<u32> = self
            .topology
            .neighbors(a)
            .iter()
            .copied()
            .filter(|g| self.topology.neighbors(b).contains(g))
            .collect();
        common.sort_unstable();
        let mut expected = [c, d];
        expected.sort_unstable();
        if common != expected {
            return None;
        }
        // Full link condition on the virtual result, not just the common-neighbor test.
        if !self.collapse_result_is_manifold(a, b) {
            return None;
        }
        // Both faces across the edge must point along the sheet, or the collapse would fold the surface.
        for &face in &[t0, t1] {
            let normal = self.triangle_normal(face)?;
            if normal.dot(sheet) <= 1e-9 {
                return None;
            }
        }
        Some(CollapseEdge { t0, t1, c, d, sheet })
    }

    /// Rewire every surviving face that loses the retired corner and reject duplicate triples.
    fn plan_collapse_rewires(
        &self,
        site: &CollapseSite,
        edge: &CollapseEdge,
    ) -> Option<Vec<(u32, [u32; 3], [u32; 3])>> {
        let a = site.a;
        let b = site.b;
        let survivor = site.survivor;
        let retired = site.retired;
        let survivor_raw = site.survivor_raw;
        let survivor_target = site.survivor_target;
        let t0 = edge.t0;
        let t1 = edge.t1;
        let c = edge.c;
        let d = edge.d;
        let sheet = edge.sheet;
        // Surviving faces keep area, orientation and baseline safety after substitution.
        let mut rewires: Vec<(u32, [u32; 3], [u32; 3])> = Vec::new();
        let mut seen_faces: Vec<u32> = vec![t0, t1];
        for &group in &[a, b] {
            for &face in self.topology.incident_triangles(group) {
                if seen_faces.contains(&face) {
                    continue;
                }
                seen_faces.push(face);
                let corners = self.topology.triangle(face)?;
                let raw_off = face as usize * 3;
                let raw = self.tris.get(raw_off..raw_off + 3)?;
                let raw = [raw[0], raw[1], raw[2]];
                let mut after = raw;
                let mut groups_after = corners;
                let mut touched = false;
                for i in 0..3 {
                    if corners[i] == retired {
                        after[i] = self.topology.members(survivor)[0];
                        groups_after[i] = survivor;
                        touched = true;
                    }
                }
                if !touched {
                    continue;
                }
                if after[0] == after[1] || after[1] == after[2] || after[2] == after[0] {
                    return None;
                }
                // The survivor corner lands on survivor_target; the retired corner was rewritten to it in after.
                let moved_pts = after.map(|v| {
                    if v == survivor_raw {
                        survivor_target
                    } else {
                        self.v(v)
                    }
                });
                let face_cross = (moved_pts[1] - moved_pts[0]).cross(moved_pts[2] - moved_pts[0]);
                if !(face_cross.length() > 1e-12) || face_cross.dot(sheet) <= 0.0 {
                    return None;
                }
                let baseline = raw.map(|vertex| self.v(vertex));
                if !Self::triangle_final_is_safe(baseline, moved_pts) {
                    return None;
                }
                let parent_double_area = triangle_cross(baseline).length();
                if face_cross.length() < parent_double_area * guards::MIN_SESSION_AREA_RATIO {
                    return None;
                }
                rewires.push((face, raw, after));
            }
        }
        // No substituted triple may already exist live; rewired-away triples vanish.
        let rewired_ids: Vec<u32> = rewires.iter().map(|(face, _, _)| *face).collect();
        let mut live_sets: Vec<[u32; 3]> = Vec::new();
        for &group in &[survivor, c, d] {
            for &face in self.topology.incident_triangles(group) {
                if face == t0 || face == t1 || rewired_ids.contains(&face) {
                    continue;
                }
                if let Some(triple) = self.topology.triangle(face) {
                    let mut sorted = triple;
                    sorted.sort_unstable();
                    live_sets.push(sorted);
                }
            }
        }
        for (_, _, after) in &rewires {
            let mut sorted = [
                self.topology.group_of(after[0]),
                self.topology.group_of(after[1]),
                self.topology.group_of(after[2]),
            ];
            sorted.sort_unstable();
            if live_sets.contains(&sorted) {
                return None;
            }
            live_sets.push(sorted);
        }
        Some(rewires)
    }

    /// Capture the two swap deletions across the edge, reading predicted state because an
    /// earlier removal can rewrite a later slot.
    fn plan_removals(
        &self,
        dying: [u32; 2],
        append_base: u32,
        predicted_live: u32,
        rewires: &[(u32, [u32; 3], [u32; 3])],
    ) -> Option<Vec<CollapseRemoval>> {
        let mut removals: Vec<CollapseRemoval> = Vec::with_capacity(2);
        let mut predicted_live = predicted_live;
        // A slot rewritten by an earlier removal reads back its predicted values.
        let mut predicted: Vec<PredictedRemovalSlot> = Vec::new();
        let mut dying = dying;
        // Descending ids: remove the live tail before the lower slot is read.
        dying.sort_unstable_by(|x, y| y.cmp(x));
        let read_slot = |session: &Self,
                         predicted: &[PredictedRemovalSlot],
                         rewired: &[(u32, [u32; 3], [u32; 3])],
                         slot: u32|
         -> Option<([u32; 3], u32, [u32; 3])> {
            if let Some(state) = predicted.iter().find(|state| state.slot == slot) {
                return Some((state.corners, state.origin, state.groups));
            }
            if let Some((_, _, after)) = rewired.iter().find(|(f, _, _)| *f == slot) {
                let off = slot as usize * 3;
                session.tris.get(off..off + 3)?;
                let origin = *session.face_origin.get(slot as usize)?;
                let triple = [
                    session.topology.group_of(after[0]),
                    session.topology.group_of(after[1]),
                    session.topology.group_of(after[2]),
                ];
                return Some((*after, origin, triple));
            }
            let off = slot as usize * 3;
            let slice = session.tris.get(off..off + 3)?;
            let corners = [slice[0], slice[1], slice[2]];
            let origin = *session.face_origin.get(slot as usize)?;
            let triple = session.topology.triangle(slot)?;
            Some((corners, origin, triple))
        };
        for &slot in &dying {
            if slot >= append_base || slot >= predicted_live {
                return None;
            }
            let last = predicted_live - 1;
            let (
                Some((tail_corners, at_last_origin, tail_groups)),
                Some((removed_corners, at_removed_origin, _)),
            ) = (
                read_slot(self, &predicted, &rewires, last),
                read_slot(self, &predicted, &rewires, slot),
            )
            else {
                return None;
            };
            removals.push(CollapseRemoval {
                slot,
                last,
                removed_corners,
                at_removed_origin,
                tail_corners,
                at_last_origin,
                tail_groups,
            });
            predicted.push(PredictedRemovalSlot {
                slot,
                corners: tail_corners,
                origin: at_last_origin,
                groups: tail_groups,
            });
            predicted_live = last;
        }
        Some(removals)
    }
}
