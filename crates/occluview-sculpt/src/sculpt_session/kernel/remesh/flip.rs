//! Edge flip planning and manifold checks for topology remeshing.

use glam::DVec3;

use super::super::topology_journal;
use super::super::{FlipFootprintLimits, FlipLimits};
use super::{LocalSurface, link_edges_are_one_fan, replacement_preserves_boundary};
use crate::SurfacePoint;
use crate::sculpt_session::{SculptSession, TopoJournal, guards, triangle_cross};
use crate::triangle_quality_3d as tri_quality;

const FLIP_GATE_EPSILON: f64 = 1e-6;

#[derive(Clone, Copy)]
struct FlipEdge {
    a: u32,
    b: u32,
    c: u32,
    d: u32,
    t0: u32,
    t1: u32,
    faces: [[u32; 3]; 2],
}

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
    groups0: [u32; 3],
    groups1: [u32; 3],
}

#[derive(Clone, Copy)]
struct FlipCandidateGate {
    old_quality: f64,
    valence_before: f64,
    valence_after: f64,
    sheet: DVec3,
    area_floor: f64,
    old_pair: [[u32; 3]; 2],
}

impl SculptSession {
    /// Flip the shared diagonal of `(a, b)` when valence or shape improves and the
    /// link stays manifold.
    pub(in crate::sculpt_session::kernel) fn try_flip_edge(
        &mut self,
        a: u32,
        b: u32,
        limits: FlipLimits,
        journal: &mut TopoJournal,
    ) -> bool {
        let Some(plan) = self.plan_flip_edge(a, b, limits.diagonal_limit_mm, limits.tolerance_mm)
        else {
            return false;
        };
        self.commit_flip_edge(plan, journal)
    }

    /// Whether the four links stay one fan, the new diagonal `(c, d)` is unused,
    /// and `new_faces` replace `t0` and `t1`.
    fn flip_result_is_manifold(&self, edge: &FlipEdge, new_faces: [[u32; 3]; 2]) -> bool {
        let FlipEdge {
            a, b, c, d, t0, t1, ..
        } = *edge;
        // `edge_triangles` ignores winding, so one lookup covers both directions.
        if !self.topology.edge_triangles(c, d).is_empty() {
            return false;
        }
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

    fn plan_flip_edge(
        &self,
        a: u32,
        b: u32,
        diagonal_limit_mm: f64,
        tolerance_mm: f64,
    ) -> Option<FlipPlan> {
        let edge = self.flip_edge(a, b, diagonal_limit_mm)?;
        let (groups0, groups1) = self.flip_candidate_faces(&edge)?;
        if !self.flip_result_is_manifold(&edge, [groups0, groups1]) {
            return None;
        }
        let raw = |group: u32| self.topology.members(group)[0];
        let before0 = edge.faces[0].map(raw);
        let before1 = edge.faces[1].map(raw);
        let after0 = [raw(groups0[0]), raw(groups0[1]), raw(groups0[2])];
        let after1 = [raw(groups1[0]), raw(groups1[1]), raw(groups1[2])];
        let mut before = LocalSurface::new();
        before.push(edge.t0, edge.faces[0].map(|group| self.group_v(group)));
        before.push(edge.t1, edge.faces[1].map(|group| self.group_v(group)));
        let mut after = LocalSurface::new();
        for (slot, corners) in [(edge.t0, after0), (edge.t1, after1)] {
            let candidate = corners.map(|vertex| self.v(vertex));
            if !Self::triangle_final_is_safe(candidate, candidate)
                || !before.covers(candidate, tolerance_mm, Some(slot))
            {
                return None;
            }
            after.push(slot, candidate);
        }
        if !after.within(
            (self.group_v(edge.a) + self.group_v(edge.b)) * 0.5,
            tolerance_mm,
            None,
        ) {
            return None;
        }
        Some(FlipPlan {
            a: edge.a,
            b: edge.b,
            c: edge.c,
            d: edge.d,
            t0: edge.t0,
            t1: edge.t1,
            before0,
            before1,
            after0,
            after1,
            groups0,
            groups1,
        })
    }

    fn flip_edge(&self, a: u32, b: u32, diagonal_limit_mm: f64) -> Option<FlipEdge> {
        if a == b {
            return None;
        }
        let component = self
            .sheet_component
            .get(a as usize)
            .copied()
            .unwrap_or(u32::MAX);
        // Winding is checked later by `replacement_preserves_boundary`.
        let incident = self.edge_faces(a, b);
        if incident.len() != 2 || incident[0] == incident[1] {
            return None;
        }
        let (t0, t1) = (incident[0], incident[1]);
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
        for &group in &[a, b, c, d] {
            if !self.group_is_live(group) {
                return None;
            }
            if self.sheet_component.get(group as usize).copied() != Some(component) {
                return None;
            }
        }
        if self.keeps_edges() {
            return None;
        }
        // A sole member per welded group maps group order onto raw indices.
        for &group in &[a, b, c, d] {
            if self.topology.members(group).len() != 1 {
                return None;
            }
        }
        if (self.group_v(c) - self.group_v(d)).length() > diagonal_limit_mm {
            return None;
        }
        Some(FlipEdge {
            a,
            b,
            c,
            d,
            t0,
            t1,
            faces: [f0, f1],
        })
    }

    /// Winding pair that improves valence or shape; `None` when neither passes.
    fn flip_candidate_faces(&self, edge: &FlipEdge) -> Option<([u32; 3], [u32; 3])> {
        let FlipEdge {
            a, b, c, d, faces, ..
        } = *edge;
        let (pa, pb, pc, pd) = (
            self.group_v(a),
            self.group_v(b),
            self.group_v(c),
            self.group_v(d),
        );
        let old_quality = tri_quality(pa, pb, pc).min(tri_quality(pb, pa, pd));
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
        let valence_before =
            deviation(a, 0.0) + deviation(b, 0.0) + deviation(c, 0.0) + deviation(d, 0.0);
        let valence_after =
            deviation(a, -1.0) + deviation(b, -1.0) + deviation(c, 1.0) + deviation(d, 1.0);
        let sheet = self.edge_sheet_normal(edge.t0, edge.t1)?;
        let mut accepted: Option<([u32; 3], [u32; 3])> = None;
        let area_floor = {
            let corner = |group: u32| self.group_v(group);
            let double_area = triangle_cross([corner(a), corner(b), corner(c)])
                .length()
                .min(triangle_cross([corner(b), corner(a), corner(d)]).length());
            double_area * guards::MIN_SESSION_AREA_RATIO
        };
        let old_pair = faces;
        let gate = FlipCandidateGate {
            old_quality,
            valence_before,
            valence_after,
            sheet,
            area_floor,
            old_pair,
        };
        for candidate in [([c, d, b], [c, a, d]), ([c, b, d], [c, d, a])] {
            let (groups0, groups1) = candidate;
            if self.flip_candidate_passes(&gate, groups0, groups1) {
                accepted = Some((groups0, groups1));
                break;
            }
        }
        accepted
    }

    fn flip_candidate_passes(
        &self,
        gate: &FlipCandidateGate,
        groups0: [u32; 3],
        groups1: [u32; 3],
    ) -> bool {
        if !replacement_preserves_boundary(&gate.old_pair, &[groups0, groups1]) {
            return false;
        }
        let q0 = tri_quality(
            self.group_v(groups0[0]),
            self.group_v(groups0[1]),
            self.group_v(groups0[2]),
        );
        let q1 = tri_quality(
            self.group_v(groups1[0]),
            self.group_v(groups1[1]),
            self.group_v(groups1[2]),
        );
        // Valence can accept unless shape falls past the epsilon; shape can
        // also accept outright.
        let valence_improves = gate.valence_after + FLIP_GATE_EPSILON < gate.valence_before;
        let quality_holds = q0.min(q1) + FLIP_GATE_EPSILON >= gate.old_quality;
        let quality_improves = q0.min(q1) > gate.old_quality + FLIP_GATE_EPSILON;
        if !((valence_improves && quality_holds) || quality_improves) {
            return false;
        }
        let face_normal = |tri: [u32; 3]| {
            (self.group_v(tri[1]) - self.group_v(tri[0]))
                .cross(self.group_v(tri[2]) - self.group_v(tri[0]))
                .normalize_or_zero()
        };
        if face_normal(groups0).dot(gate.sheet) <= 1e-9
            || face_normal(groups1).dot(gate.sheet) <= 1e-9
        {
            return false;
        }
        let smallest = triangle_cross([
            self.group_v(groups0[0]),
            self.group_v(groups0[1]),
            self.group_v(groups0[2]),
        ])
        .length()
        .min(
            triangle_cross([
                self.group_v(groups1[0]),
                self.group_v(groups1[1]),
                self.group_v(groups1[2]),
            ])
            .length(),
        );
        if smallest < gate.area_floor {
            return false;
        }
        true
    }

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
            groups0,
            groups1,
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
        self.topology.rewrite_triangle(t0, groups0);
        self.topology.rewrite_triangle(t1, groups1);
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
        for &group in &[a, b, c, d] {
            let mut row = self.topology.incident_or_empty(group);
            row.retain(|&tri| tri != t0 && tri != t1);
            if groups0.contains(&group) {
                row.push(t0);
            }
            if groups1.contains(&group) {
                row.push(t1);
            }
            Self::set_incident_row(&mut self.topology, group, row);
        }
        let scope = [a, b, c, d];
        Self::refresh_neighbor_rows(&mut self.topology, &scope);
        // The ray grid catches up at the end of the step.
        self.topo_touched.extend_from_slice(&scope);
        true
    }

    /// Flip admissible footprint edges up to `max_candidates_per_dab` within the budget.
    pub(in crate::sculpt_session::kernel) fn flip_footprint(
        &mut self,
        region: &[SurfacePoint],
        limits: FlipFootprintLimits<'_>,
        journal: &mut TopoJournal,
    ) {
        let policy = limits.policy;
        let target = limits.target;
        if !target.is_finite()
            || target <= 0.0
            || !policy.split_hysteresis.is_finite()
            || policy.split_hysteresis <= 0.0
        {
            return;
        }
        let diagonal_limit_mm = target * policy.split_hysteresis;
        if !diagonal_limit_mm.is_finite() || diagonal_limit_mm <= 0.0 {
            return;
        }
        let flip_limits = FlipLimits {
            diagonal_limit_mm,
            tolerance_mm: limits.tolerance_mm,
        };
        let mut edges: Vec<(u32, u32)> = Vec::new();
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
            if self.try_flip_edge(a, b, flip_limits, journal) {
                self.dab_topo_ops += 1;
            }
        }
    }
}
