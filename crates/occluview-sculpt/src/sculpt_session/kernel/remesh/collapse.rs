//! Edge collapse planning: landing sites, survivors, manifold checks, and rewires.

use glam::DVec3;

use super::super::CollapseLimits;
use super::LocalSurface;
use crate::SurfacePoint;
use crate::sculpt_session::{SculptSession, TopoJournal, guards, stored_position, triangle_cross};

mod commit;

/// State one swap removal leaves in a slot an earlier removal may have rewritten.
struct PredictedRemovalSlot {
    slot: u32,
    corners: [u32; 3],
    origin: u32,
    groups: [u32; 3],
}

struct CollapsePlan {
    survivor: u32,
    retired: u32,
    survivor_raw: u32,
    retired_raw: u32,
    survivor_target: DVec3,
    survivor_material: Option<OpeningFrame>,
    /// `(face, before, after)` for every surviving face that changes a corner.
    rewires: Vec<(u32, [u32; 3], [u32; 3])>,
    removals: Vec<CollapseRemoval>,
}

/// A vertex's point and unit normal on the stroke-opening surface.
#[derive(Clone, Copy)]
struct OpeningFrame {
    point: DVec3,
    normal: DVec3,
}

struct CollapseRemoval {
    slot: u32,
    last: u32,
    removed_corners: [u32; 3],
    at_removed_origin: u32,
    tail_corners: [u32; 3],
    at_last_origin: u32,
    tail_groups: [u32; 3],
}

struct CollapseSite {
    a: u32,
    b: u32,
    survivor: u32,
    retired: u32,
    survivor_raw: u32,
    retired_raw: u32,
    survivor_target: DVec3,
    survivor_material: Option<OpeningFrame>,
}

struct CollapseEdge {
    t0: u32,
    t1: u32,
    c: u32,
    d: u32,
    sheet: DVec3,
}

impl SculptSession {
    /// Collapse a short welded edge; a boundary survivor stays pinned.
    fn try_collapse_edge(
        &mut self,
        a: u32,
        b: u32,
        limits: CollapseLimits<'_>,
        journal: &mut TopoJournal,
    ) -> bool {
        let Some(plan) = self.plan_collapse_edge(a, b, limits) else {
            return false;
        };
        self.commit_collapse_edge(plan, journal)
    }

    pub(in crate::sculpt_session::kernel) fn collapse_footprint(
        &mut self,
        region: &[SurfacePoint],
        limits: CollapseLimits<'_>,
        journal: &mut TopoJournal,
    ) {
        let edges = self.footprint_edges(region, limits.policy.max_candidates_per_dab);
        for (a, b) in edges {
            if !self.topology_operation_open(limits.policy, journal) {
                break;
            }
            if self.try_collapse_edge(a, b, limits, journal) {
                self.dab_topo_ops += 1;
            }
        }
    }

    /// Decide whether `(a, b)` may be collapsed and describe how. Reads only.
    fn plan_collapse_edge(
        &self,
        a: u32,
        b: u32,
        limits: CollapseLimits<'_>,
    ) -> Option<CollapsePlan> {
        let policy = limits.policy;
        let target = limits.target;
        if a == b
            || !target.is_finite()
            || target <= 0.0
            || !policy.split_hysteresis.is_finite()
            || policy.split_hysteresis <= 0.0
        {
            return None;
        }
        let length = (self.group_v(a) - self.group_v(b)).length();
        if length >= policy.collapse_threshold(target) {
            return None;
        }
        let site = self.plan_collapse_site(a, b)?;
        // No surviving edge may exceed the split threshold, or the next pass would split it.
        let limit = target * policy.split_hysteresis;
        if !self.collapse_survivors_cover(&site, limit, limits.tolerance_mm) {
            return None;
        }
        let edge = self.collapse_site_faces(&site, limits.append_base)?;
        let rewires = self.plan_collapse_rewires(&site, &edge)?;
        let removals = self.plan_removals(
            [edge.t0, edge.t1],
            limits.append_base,
            self.live_tris,
            &rewires,
        )?;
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

    /// Survivor, landing point and material for `(a, b)`: a boundary endpoint
    /// survives pinned, else the midpoint is stored and ties go to the lower id.
    fn plan_collapse_site(&self, a: u32, b: u32) -> Option<CollapseSite> {
        // A midpoint can lengthen the survivor's other edges; check them at the landing point.
        let mid = stored_position((self.group_v(a) + self.group_v(b)) * 0.5);
        if !mid.is_finite() {
            return None;
        }
        // Keep an endpoint on the open boundary so it stays fixed; ties go to the lower id.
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
        let survivor_material = (!survivor_pinned).then(|| OpeningFrame {
            point: (self.reference_group_v(a) + self.reference_group_v(b)) * 0.5,
            // Interpolate the opening frame, as a split does; opposed normals keep the survivor's.
            normal: (self.reference_group_n(a) + self.reference_group_n(b))
                .try_normalize()
                .unwrap_or_else(|| self.reference_group_n(survivor)),
        });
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

    /// Whether the surviving faces cover the patch and every edge from the landing
    /// point is at most `limit`.
    fn collapse_survivors_cover(&self, site: &CollapseSite, limit: f64, tolerance: f64) -> bool {
        let a = site.a;
        let b = site.b;
        let survivor_target = site.survivor_target;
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

    /// Two faces and opposite corners `c` and `d` across `(a, b)` when the edge is
    /// two-face, both groups single-member live groups on one sheet with common
    /// neighbors `{c, d}` and a manifold collapse.
    fn collapse_site_faces(&self, site: &CollapseSite, append_base: u32) -> Option<CollapseEdge> {
        let a = site.a;
        let b = site.b;
        if self.keeps_edges() {
            return None;
        }
        for &group in &[a, b] {
            if self.topology.members(group).len() != 1 {
                return None;
            }
        }
        let incident = self.edge_faces(a, b);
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
        // Both faces across the edge must point along the sheet, or the collapse
        // would fold the surface.
        for &face in &[t0, t1] {
            let normal = self.triangle_normal(face)?;
            if normal.dot(sheet) <= 1e-9 {
                return None;
            }
        }
        Some(CollapseEdge {
            t0,
            t1,
            c,
            d,
            sheet,
        })
    }

    /// Rewire surviving faces that contain the retired corner and reject folded,
    /// sliver or duplicate results; reads only.
    fn plan_collapse_rewires(
        &self,
        site: &CollapseSite,
        edge: &CollapseEdge,
    ) -> Option<Vec<(u32, [u32; 3], [u32; 3])>> {
        let rewires = self.collect_collapse_rewires(site, edge)?;
        self.collapse_rewires_are_unique(&rewires, site, edge)?;
        Some(rewires)
    }

    fn collect_collapse_rewires(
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
        let sheet = edge.sheet;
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
        Some(rewires)
    }

    fn collapse_rewires_are_unique(
        &self,
        rewires: &[(u32, [u32; 3], [u32; 3])],
        site: &CollapseSite,
        edge: &CollapseEdge,
    ) -> Option<()> {
        let c = edge.c;
        let d = edge.d;
        let survivor = site.survivor;
        let t0 = edge.t0;
        let t1 = edge.t1;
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
        for (_, _, after) in rewires {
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
        Some(())
    }

    /// Capture the two swap deletions across the edge; an earlier removal can rewrite a later slot.
    fn plan_removals(
        &self,
        dying: [u32; 2],
        append_base: u32,
        predicted_live: u32,
        rewires: &[(u32, [u32; 3], [u32; 3])],
    ) -> Option<Vec<CollapseRemoval>> {
        let mut removals: Vec<CollapseRemoval> = Vec::with_capacity(2);
        let mut predicted_live = predicted_live;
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
                read_slot(self, &predicted, rewires, last),
                read_slot(self, &predicted, rewires, slot),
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
