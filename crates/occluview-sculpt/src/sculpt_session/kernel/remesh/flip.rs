use super::*;
// The quality law has one definition in the crate root; this alias only
// renames it for local call sites.
use crate::triangle_quality_3d as tri_quality;

/// Face rewrites and index updates for one validated diagonal flip.
struct FlipPlan {
    a: u32,
    b: u32,
    c: u32,
    d: u32,
    t0: u32,
    t1: u32,
    before0: [u32; 3],
    before1: [u32; 3],
    after0: [u32; 3],
    after1: [u32; 3],
    n0: [u32; 3],
    n1: [u32; 3],
}

impl SculptSession {
    /// Replace the shared diagonal of two adjacent faces when the swap improves
    /// valence or the worst triangle quality. Validation and mutation are
    /// separate.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::sculpt_session::kernel) fn try_flip_edge(
        &mut self,
        a: u32,
        b: u32,
        diagonal_limit_mm: f64,
        tolerance_mm: f64,
        journal: &mut TopoJournal,
    ) -> bool {
        let Some(plan) = self.plan_flip_edge(a, b, diagonal_limit_mm, tolerance_mm) else {
            return false;
        };
        self.commit_flip_edge(plan, journal)
    }

    /// Virtual result of a flip `(a,b) -> (c,d)`: links of a,b,c,d must stay
    /// single fans. The new diagonal must not already exist.
    #[allow(clippy::too_many_arguments)]
    fn flip_result_is_manifold(&self, a: u32, b: u32, c: u32, d: u32, t0: u32, t1: u32) -> bool {
        if !self.topology.edge_triangles(c, d).is_empty()
            || !self.topology.edge_triangles(d, c).is_empty()
        {
            return false;
        }
        let new_faces = [[c, d, b], [d, c, a]];
        for &v in &[a, b, c, d] {
            let mut edges: Vec<(u32, u32)> = Vec::new();
            for &slot in self.topology.incident_triangles(v) {
                if slot == t0 || slot == t1 {
                    continue;
                }
                let Some(corners) = self.topology.triangle(slot) else {
                    continue;
                };
                if !corners.contains(&v) {
                    continue;
                }
                let others: Vec<u32> = corners.iter().copied().filter(|&g| g != v).collect();
                if others.len() != 2 {
                    return false;
                }
                edges.push((others[0], others[1]));
            }
            for face in &new_faces {
                if face.contains(&v) {
                    let others: Vec<u32> = face.iter().copied().filter(|&g| g != v).collect();
                    if others.len() != 2 || others[0] == others[1] {
                        return false;
                    }
                    edges.push((others[0], others[1]));
                }
            }
            if !link_edges_are_one_fan(&edges) {
                return false;
            }
        }
        true
    }

    /// Decide whether the diagonal `(a, b)` may be flipped, and describe how.
    /// Reads only: every rejection returns `None` with the surface untouched.
    #[allow(clippy::too_many_lines)]
    fn plan_flip_edge(
        &self,
        a: u32,
        b: u32,
        diagonal_limit_mm: f64,
        tolerance_mm: f64,
    ) -> Option<FlipPlan> {
        if a == b {
            return None;
        }
        // Retired groups are gone and sheets never fuse: every corner
        // shares one live component.
        let component = self
            .sheet_component
            .get(a as usize)
            .copied()
            .unwrap_or(u32::MAX);
        // One face per direction: a clean interior edge carries its two
        // incident triangles with opposite orientations.
        let mut incident = self.topology.edge_triangles(a, b).to_vec();
        incident.extend_from_slice(&self.topology.edge_triangles(b, a));
        incident.sort_unstable();
        incident.dedup();
        if incident.len() != 2 || incident[0] == incident[1] {
            return None;
        }
        let (t0, t1) = (incident[0], incident[1]);
        // The edge rows nominate candidate faces; each face is re-verified
        // against this edge. The opposite corner is found in group space:
        // group ids equal vertex ids only on an unwelded, undensified surface.
        let opposite_corner = |session: &Self, tri: u32| -> Option<([u32; 3], u32)> {
            let groups = session.topology.triangle(tri)?;
            for slot in 0..3 {
                let (from, to) = (groups[slot], groups[(slot + 1) % 3]);
                if (from == a && to == b) || (from == b && to == a) {
                    return Some((groups, groups[(slot + 2) % 3]));
                }
            }
            None
        };
        let (Some((f0, c)), Some((f1, d))) = (opposite_corner(self, t0), opposite_corner(self, t1))
        else {
            return None;
        };
        if a == c || a == d || b == c || b == d || c == d {
            return None;
        }
        // A flip rewrites corners, never vertex positions, so there is no move to
        // check. Liveness, sheet component and weld membership gate the corners
        // here; the new faces are validated below.
        for &group in &[a, b, c, d] {
            if !self.group_is_live(group) {
                return None;
            }
            if self.sheet_component.get(group as usize).copied() != Some(component) {
                return None;
            }
        }
        // Every corner must be the sole member of its welded group, so
        // group-space rewiring maps onto raw indices one-to-one.
        for &group in &[a, b, c, d] {
            if self.topology.members(group).len() != 1 {
                return None;
            }
        }
        // The replacement diagonal must not already exist.
        if !self.topology.edge_triangles(c, d).is_empty()
            || !self.topology.edge_triangles(d, c).is_empty()
        {
            return None;
        }
        // Nor may it be longer than the splitter would tolerate.
        if (self.group_v(c) - self.group_v(d)).length() > diagonal_limit_mm {
            return None;
        }
        let (pa, pb, pc, pd) = (
            self.group_v(a),
            self.group_v(b),
            self.group_v(c),
            self.group_v(d),
        );
        let old_quality = tri_quality(pa, pb, pc).min(tri_quality(pb, pa, pd));
        // Valence objective: a flip moves one neighbour from each of `a` and `b`
        // to `c` and `d`. Summing the squared deviation from the regular valence
        // (six interior, four boundary) lets a flip walk a fan toward regular
        // while refusing a trade that fixes one vertex by breaking two.
        let valence = |group: u32| self.topology.neighbors(group).len() as f64;
        let desired = |group: u32| {
            if self.group_is_boundary(group) {
                4.0
            } else {
                6.0
            }
        };
        let deviation = |group: u32, delta: f64| {
            let excess = valence(group) + delta - desired(group);
            excess * excess
        };
        // a and b each lose one neighbour; c and d each gain one.
        let valence_before =
            deviation(a, 0.0) + deviation(b, 0.0) + deviation(c, 0.0) + deviation(d, 0.0);
        let valence_after =
            deviation(a, -1.0) + deviation(b, -1.0) + deviation(c, 1.0) + deviation(d, 1.0);
        // The orientation reference comes from the two faces this edge carries,
        // not from the brush.
        let sheet = self.edge_sheet_normal(t0, t1)?;
        let mut accepted: Option<([u32; 3], [u32; 3])> = None;
        // Preserve the scale of the two faces. Material coordinates do not
        // describe the replacement diagonal.
        let area_floor = {
            let corner = |group: u32| self.group_v(group);
            let double_area = triangle_cross([corner(a), corner(b), corner(c)])
                .length()
                .min(triangle_cross([corner(b), corner(a), corner(d)]).length());
            double_area * guards::MIN_SESSION_AREA_RATIO
        };
        let old_pair = [f0, f1];
        for candidate in [([c, d, b], [c, a, d]), ([c, b, d], [c, d, a])] {
            let (n0, n1) = candidate;
            if !replacement_preserves_raw_boundary(&old_pair, &[n0, n1]) {
                continue;
            }
            let q0 = tri_quality(
                self.group_v(n0[0]),
                self.group_v(n0[1]),
                self.group_v(n0[2]),
            );
            let q1 = tri_quality(
                self.group_v(n1[0]),
                self.group_v(n1[1]),
                self.group_v(n1[2]),
            );
            // Valence decides; quality is a veto with the same epsilon. A flip
            // may trade a little shape for a valence gain, never the reverse.
            // Interior vertices aim for six neighbours, boundary vertices for
            // four.
            let valence_improves = valence_after + FLIP_GATE_EPSILON < valence_before;
            let quality_holds = q0.min(q1) + FLIP_GATE_EPSILON >= old_quality;
            let quality_improves = q0.min(q1) > old_quality + FLIP_GATE_EPSILON;
            if !((valence_improves && quality_holds) || quality_improves) {
                continue;
            }
            let face_normal = |tri: [u32; 3]| {
                (self.group_v(tri[1]) - self.group_v(tri[0]))
                    .cross(self.group_v(tri[2]) - self.group_v(tri[0]))
                    .normalize_or_zero()
            };
            if face_normal(n0).dot(sheet) <= 1e-9 || face_normal(n1).dot(sheet) <= 1e-9 {
                continue;
            }
            let smallest = triangle_cross([
                self.group_v(n0[0]),
                self.group_v(n0[1]),
                self.group_v(n0[2]),
            ])
            .length()
            .min(
                triangle_cross([
                    self.group_v(n1[0]),
                    self.group_v(n1[1]),
                    self.group_v(n1[2]),
                ])
                .length(),
            );
            if smallest < area_floor {
                continue;
            }
            accepted = Some((n0, n1));
            break;
        }
        let (n0, n1) = accepted?;
        // Virtual result: the links of a, b, c and d must stay single fans.
        // Checked after the cheap shape and valence tests; it reads the corners,
        // not the chosen winding.
        if !self.flip_result_is_manifold(a, b, c, d, t0, t1) {
            return None;
        }
        // Raw corners follow the group order one-to-one through the
        // single-member gate above.
        let raw = |group: u32| self.topology.members(group)[0];
        let before0 = f0.map(raw);
        let before1 = f1.map(raw);
        let after0 = [raw(n0[0]), raw(n0[1]), raw(n0[2])];
        let after1 = [raw(n1[0]), raw(n1[1]), raw(n1[2])];
        // The two new faces must stay on the two they replace, and the removed
        // diagonal on the new pair: the only places two triangulations of the
        // same four points can part.
        let mut before = LocalSurface::new();
        before.push(t0, f0.map(|group| self.group_v(group)));
        before.push(t1, f1.map(|group| self.group_v(group)));
        let mut after = LocalSurface::new();
        for (slot, corners) in [(t0, after0), (t1, after1)] {
            let candidate = corners.map(|vertex| self.v(vertex));
            if !Self::triangle_final_is_safe(candidate, candidate)
                || !before.covers(candidate, tolerance_mm, Some(slot))
            {
                return None;
            }
            after.push(slot, candidate);
        }
        if !after.within((pa + pb) * 0.5, tolerance_mm, None) {
            return None;
        }
        Some(FlipPlan {
            a,
            b,
            c,
            d,
            t0,
            t1,
            before0,
            before1,
            after0,
            after1,
            n0,
            n1,
        })
    }

    /// Apply a validated flip. The face slots must still match the planned
    /// corners before any mutation occurs.
    fn commit_flip_edge(&mut self, plan: FlipPlan, journal: &mut TopoJournal) -> bool {
        let FlipPlan {
            a,
            b,
            c,
            d,
            t0,
            t1,
            before0,
            before1,
            after0,
            after1,
            n0,
            n1,
        } = plan;
        let offset0 = t0 as usize * 3;
        let offset1 = t1 as usize * 3;
        if self.tris.get(offset0..offset0 + 3) != Some(&before0[..])
            || self.tris.get(offset1..offset1 + 3) != Some(&before1[..])
        {
            return false;
        }
        self.tris[offset0..offset0 + 3].copy_from_slice(&after0);
        self.tris[offset1..offset1 + 3].copy_from_slice(&after1);
        self.topology.rewrite_triangle(t0, n0);
        self.topology.rewrite_triangle(t1, n1);
        journal.push_rewire(topology_journal::TopoRewire {
            tri: t0,
            before: before0,
            after: after0,
        });
        journal.push_rewire(topology_journal::TopoRewire {
            tri: t1,
            before: before1,
            after: after1,
        });
        // Incident rows recomputed exactly: only the two rewired faces
        // change membership, and only for the four corner groups.
        for &group in &[a, b, c, d] {
            let mut row = self.topology.incident_or_empty(group);
            row.retain(|&tri| tri != t0 && tri != t1);
            if n0.contains(&group) {
                row.push(t0);
            }
            if n1.contains(&group) {
                row.push(t1);
            }
            Self::set_incident_row(&mut self.topology, group, row);
        }
        let scope = [a, b, c, d];
        Self::refresh_neighbor_rows(&mut self.topology, &scope);
        // The ray grid catches up at the end of the step, with every face the
        // cycle touched.
        self.topo_touched.extend_from_slice(&scope);
        true
    }

    /// Flip every admissible interior edge of the footprint whose diagonal
    /// is worth replacing. Bounded by the policy op budget and the per-dab
    /// candidate cap.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::sculpt_session::kernel) fn flip_footprint(
        &mut self,
        region: &[SurfacePoint],
        policy: &RemeshPolicy,
        target: f64,
        tolerance_mm: f64,
        journal: &mut TopoJournal,
    ) {
        // The replacement edge must stay below the split threshold, so a flip
        // cannot create an edge eligible for an immediate split. With no usable
        // target, the quality and valence terms alone decide.
        let diagonal_limit_mm = if target.is_finite() && target > 0.0 {
            target * policy.split_hysteresis
        } else {
            // No usable target: leave the replacement edge unconstrained.
            f64::INFINITY
        };
        let mut edges: Vec<(u32, u32)> = Vec::new();
        // Each edge once, at its first visit in footprint order, by stamp: a
        // neighbour already walked has listed the edge already.
        let walked = self.next_stamp();
        'walk: for point in region {
            let group = point.group;
            self.group_stamp[group as usize] = walked;
            for &neighbor in self.topology.neighbors(group) {
                if edges.len() >= policy.max_candidates_per_dab {
                    break 'walk;
                }
                if self.group_stamp[neighbor as usize] == walked {
                    continue;
                }
                edges.push(if group < neighbor {
                    (group, neighbor)
                } else {
                    (neighbor, group)
                });
            }
        }
        for (a, b) in edges {
            if !self.topology_operation_open(policy, journal) {
                break;
            }
            if self.try_flip_edge(a, b, diagonal_limit_mm, tolerance_mm, journal) {
                self.dab_topo_ops += 1;
            }
        }
    }
}
