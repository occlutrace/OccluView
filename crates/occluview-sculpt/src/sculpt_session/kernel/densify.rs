//! Densify: the split stage of the isotropic cycle.

use glam::DVec3;

use super::remesh;
use super::topology_journal::{TopoAddedVert, TopoRewire};
use crate::RemeshPolicy;
use crate::hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use crate::sculpt_session::{
    Dab, SculptSession, SurfacePoint, TopoJournal, guards, stored_position, triangle_cross,
    triangle_quality,
};

#[derive(Clone, Copy)]
struct EdgeSplitFace {
    tri: u32,
    slot: usize,
    pair: (u32, u32),
    corners: [u32; 3],
}

#[derive(Clone, Copy)]
struct SplitEdge {
    a_group: u32,
    b_group: u32,
    split_vertex: u32,
    split_group: u32,
}

#[derive(Clone, Copy)]
struct EdgeEnds {
    a_group: u32,
    b_group: u32,
}

struct SplitOutputs<'a> {
    new_tris: &'a mut Vec<u32>,
    fresh_groups: &'a mut Vec<(u32, u32)>,
}

struct SplitRun {
    region_set: HashSet<u32>,
    region_list: Vec<u32>,
    snap: HashMap<(u32, u32, u32), u32>,
    fresh: Vec<(u32, u32, u32, u32)>,
    reused: Vec<u32>,
    new_tris: Vec<u32>,
    tri_base: u32,
    rewired_mark: usize,
}

impl EdgeSplitFace {
    fn split_corners(self, edge: SplitEdge) -> ([u32; 3], [u32; 3]) {
        let before = self.corners;
        if self.pair == (edge.a_group, edge.b_group) {
            let mut inplace = before;
            inplace[self.slot] = edge.split_vertex;
            (
                inplace,
                [
                    before[self.slot],
                    edge.split_vertex,
                    before[(self.slot + 2) % 3],
                ],
            )
        } else {
            let mut inplace = before;
            inplace[(self.slot + 1) % 3] = edge.split_vertex;
            (
                inplace,
                [
                    edge.split_vertex,
                    before[(self.slot + 1) % 3],
                    before[(self.slot + 2) % 3],
                ],
            )
        }
    }
}

fn midpoint_f32(a: DVec3, b: DVec3) -> Option<DVec3> {
    let mid = (a + b) * 0.5;
    // Rounded to f32 like open-time positions, not projected or relaxed.
    let rounded = DVec3::new(
        mid.x as f32 as f64,
        mid.y as f32 as f64,
        mid.z as f32 as f64,
    );
    if !rounded.is_finite() {
        return None;
    }
    if (rounded - a).length() == 0.0 || (rounded - b).length() == 0.0 {
        return None;
    }
    Some(rounded)
}

fn position_key(p: DVec3) -> (u32, u32, u32) {
    crate::surface_topology::position_key([p.x as f32, p.y as f32, p.z as f32])
}

impl SculptSession {
    /// Incident faces of edge (a, b); empty when stale.
    fn edge_split_plan(&self, a_group: u32, b_group: u32) -> Vec<EdgeSplitFace> {
        let mut plan = Vec::new();
        for tri in self.topology.edge_triangles(a_group, b_group).to_vec() {
            let offset = tri as usize * 3;
            let Some(before) = self
                .tris
                .get(offset..offset + 3)
                .map(|corners| [corners[0], corners[1], corners[2]])
            else {
                continue;
            };
            let groups = [
                self.topology.group_of(before[0]),
                self.topology.group_of(before[1]),
                self.topology.group_of(before[2]),
            ];
            for s in 0..3 {
                let pair = (groups[s], groups[(s + 1) % 3]);
                if pair == (a_group, b_group) || pair == (b_group, a_group) {
                    plan.push(EdgeSplitFace {
                        tri,
                        slot: s,
                        pair,
                        corners: before,
                    });
                    break;
                }
            }
        }
        plan
    }

    fn rewire_edge_split(
        &mut self,
        plan: &[EdgeSplitFace],
        journal: &mut TopoJournal,
        edge: SplitEdge,
        new_tris: &mut Vec<u32>,
    ) {
        let mut scope: Vec<u32> = vec![edge.a_group, edge.b_group, edge.split_group];
        for &face in plan {
            let tri = face.tri;
            let before = face.corners;
            let offset = tri as usize * 3;
            let groups = [
                self.topology.group_of(before[0]),
                self.topology.group_of(before[1]),
                self.topology.group_of(before[2]),
            ];
            let (in_place, added) = face.split_corners(edge);
            self.tris[offset] = in_place[0];
            self.tris[offset + 1] = in_place[1];
            self.tris[offset + 2] = in_place[2];
            // Recompute from the written vertices so soup duplicates agree.
            let written = [
                self.topology.group_of(in_place[0]),
                self.topology.group_of(in_place[1]),
                self.topology.group_of(in_place[2]),
            ];
            self.topology.rewrite_triangle(tri, written);
            let new_id = self.topology.append_triangle([
                self.topology.group_of(added[0]),
                self.topology.group_of(added[1]),
                self.topology.group_of(added[2]),
            ]);
            let new_offset = self.tris.len();
            self.tris.extend_from_slice(&added);
            debug_assert_eq!(new_id as usize, new_offset / 3);
            journal.push_rewire(TopoRewire {
                tri,
                before,
                after: in_place,
            });
            journal.push_added_tri(added);
            self.live_tris += 1;
            journal.live_tris += 1;
            let origin = self.face_origin[tri as usize];
            self.face_origin.push(origin);
            journal.added_origins.push(origin);
            new_tris.push(new_id);
            let added_triple = [
                self.topology.group_of(added[0]),
                self.topology.group_of(added[1]),
                self.topology.group_of(added[2]),
            ];
            for &member in written.iter().chain(added_triple.iter()) {
                if !scope.contains(&member) {
                    scope.push(member);
                }
            }
            for &member in groups
                .iter()
                .chain(written.iter())
                .chain(added_triple.iter())
            {
                let mut row = self.topology.incident_or_empty(member);
                let was_listed = row.contains(&tri);
                if written.contains(&member) && !was_listed {
                    row.push(tri);
                    Self::set_incident_row(&mut self.topology, member, row);
                } else if !written.contains(&member) && was_listed {
                    row.retain(|&candidate| candidate != tri);
                    Self::set_incident_row(&mut self.topology, member, row);
                }
            }
            for &member in &added_triple {
                let mut row = self.topology.incident_or_empty(member);
                if !row.contains(&new_id) {
                    row.push(new_id);
                    Self::set_incident_row(&mut self.topology, member, row);
                }
            }
        }
        Self::refresh_neighbor_rows(&mut self.topology, &scope);
    }

    /// Validate both children against the live parent; `u32::MAX` means the split vertex.
    fn split_children_pass_quality(
        &self,
        plan: &[EdgeSplitFace],
        a_group: u32,
        b_group: u32,
        mid: DVec3,
    ) -> bool {
        let position = |corner: u32| {
            if corner == u32::MAX {
                mid
            } else {
                self.v(corner)
            }
        };
        let edge = SplitEdge {
            a_group,
            b_group,
            split_vertex: u32::MAX,
            split_group: u32::MAX,
        };
        for &face in plan {
            let before = face.corners;
            let (in_place, added) = face.split_corners(edge);
            let parent = before.map(position);
            let parent_area = triangle_cross(parent).length();
            let quality_floor =
                triangle_quality(parent, parent_area).min(crate::SLIVER_QUALITY_FLOOR);
            for child in [in_place, added] {
                let points = child.map(position);
                let double_area = triangle_cross(points).length();
                if double_area < parent_area * guards::MIN_SESSION_AREA_RATIO
                    || triangle_quality(points, double_area) + 1e-12 < quality_floor
                    || !Self::triangle_final_is_safe(parent, points)
                {
                    return false;
                }
            }
        }
        true
    }

    /// Lowest-id live same-sheet group at `mid`'s stored f32 position; excludes the edge ends.
    fn grid_snapped_group(&self, mid: DVec3, a_group: u32, b_group: u32) -> Option<u32> {
        let mut nearby = Vec::new();
        self.brush_grid.query_radius(mid, 1e-4, &mut nearby);
        let wanted = position_key(mid);
        let mut found = None;
        for candidate in nearby {
            if candidate == a_group || candidate == b_group {
                continue;
            }
            if position_key(self.group_v(candidate)) == wanted
                && self.sheet_component.get(candidate as usize).copied()
                    == self.sheet_component.get(a_group as usize).copied()
                && self.group_is_live(candidate)
            {
                found = Some(found.map_or(candidate, |best: u32| best.min(candidate)));
            }
        }
        found
    }

    /// Split or weld edge (a, b) at its midpoint, returning the new or reused group.
    fn split_welded_edge(
        &mut self,
        journal: &mut TopoJournal,
        snap: &HashMap<(u32, u32, u32), u32>,
        ends: EdgeEnds,
        out: &mut SplitOutputs<'_>,
    ) -> Option<u32> {
        let EdgeEnds { a_group, b_group } = ends;
        if self.topology.edge_triangles(a_group, b_group).len() > 2 {
            return None;
        }
        // Plan before minting so a skipped split strands no row-less group.
        let plan = self.edge_split_plan(a_group, b_group);
        if plan.is_empty() {
            return None;
        }
        let mid = midpoint_f32(self.group_v(a_group), self.group_v(b_group))?;
        let reference_mid = stored_position(
            (self.reference_group_v(a_group) + self.reference_group_v(b_group)) * 0.5,
        );
        if !self.split_children_pass_quality(&plan, a_group, b_group, mid) {
            return None;
        }
        if let Some(existing) = snap
            .get(&position_key(mid))
            .copied()
            .filter(|&existing| self.weld_candidate(&plan, existing, a_group, b_group))
            .or_else(|| {
                self.grid_snapped_group(mid, a_group, b_group)
                    .filter(|&existing| self.weld_candidate(&plan, existing, a_group, b_group))
            })
        {
            let vertex = self.topology.representative(existing);
            self.rewire_edge_split(
                &plan,
                journal,
                SplitEdge {
                    a_group,
                    b_group,
                    split_vertex: vertex,
                    split_group: existing,
                },
                out.new_tris,
            );
            return Some(existing);
        }
        let (vertex, group) = self.mint_split_group(ends, mid, reference_mid);
        // Record the vertex before the rewires that reference it.
        let record = journal.added_verts.len() as u32;
        journal.push_added_vert(TopoAddedVert {
            vertex,
            group,
            pos: [mid.x as f32, mid.y as f32, mid.z as f32],
            nrm: [0.0; 3],
            ref_nrm: [0.0; 3],
            reference: [
                reference_mid.x as f32,
                reference_mid.y as f32,
                reference_mid.z as f32,
            ],
            budget: 0.0,
            area: 0.0,
            component: self.sheet_component[group as usize],
        });
        out.fresh_groups.push((group, record));
        self.rewire_edge_split(
            &plan,
            journal,
            SplitEdge {
                a_group,
                b_group,
                split_vertex: vertex,
                split_group: group,
            },
            out.new_tris,
        );
        Some(group)
    }

    fn mint_split_group(&mut self, ends: EdgeEnds, mid: DVec3, reference_mid: DVec3) -> (u32, u32) {
        let EdgeEnds { a_group, b_group } = ends;
        let vertex = (self.verts.len() / 3) as u32;
        self.dab_added_parents.push((
            vertex,
            self.topology.representative(a_group),
            self.topology.representative(b_group),
        ));
        self.verts
            .extend_from_slice(&[mid.x as f32, mid.y as f32, mid.z as f32]);
        self.brush_normals.extend_from_slice(&[0.0, 0.0, 0.0]);
        self.stroke_mark.push(0);
        self.material_mark.push(0);
        self.dirty_marks.push(0);
        self.reference_verts.extend_from_slice(&[
            reference_mid.x as f32,
            reference_mid.y as f32,
            reference_mid.z as f32,
        ]);
        // Keep the parent's wall reserve; interpolate the opening frame.
        let reference_normal =
            (self.reference_group_n(a_group) + self.reference_group_n(b_group)).normalize_or_zero();
        let reference_normal = if reference_normal.length() > 1e-12 {
            reference_normal
        } else {
            self.reference_group_n(a_group)
        };
        self.reference_normals.extend_from_slice(&[
            reference_normal.x as f32,
            reference_normal.y as f32,
            reference_normal.z as f32,
        ]);
        let group = self.topology.append_group(vertex);
        self.grow_group_slot();
        self.sheet_component[group as usize] = self.sheet_component[a_group as usize];
        self.inherit_stroke_normal(group, a_group, b_group);
        self.inherit_wall_reading(group, a_group, b_group);
        (vertex, group)
    }
}

impl SculptSession {
    fn weld_candidate(
        &self,
        plan: &[EdgeSplitFace],
        existing: u32,
        a_group: u32,
        b_group: u32,
    ) -> bool {
        existing != a_group
            && existing != b_group
            && self.sheet_component.get(existing as usize).copied()
                == self.sheet_component.get(a_group as usize).copied()
            && self.group_is_live(existing)
            && self.split_reuse_preserves_manifold(plan, existing, a_group, b_group)
    }

    /// Whether replacing `plan`'s faces with children that reuse `existing`
    /// keeps every link one fan.
    fn split_reuse_preserves_manifold(
        &self,
        plan: &[EdgeSplitFace],
        existing: u32,
        a_group: u32,
        b_group: u32,
    ) -> bool {
        if !self.group_is_live(existing) {
            return false;
        }
        let split_vertex = self.topology.representative(existing);
        let replaced: Vec<u32> = plan.iter().map(|face| face.tri).collect();
        let mut new_faces: Vec<[u32; 3]> = Vec::with_capacity(plan.len() * 2);
        let mut affected: Vec<u32> = vec![existing];
        let edge = SplitEdge {
            a_group,
            b_group,
            split_vertex,
            split_group: u32::MAX,
        };
        for face in plan {
            for group in face.corners.map(|corner| self.topology.group_of(corner)) {
                if !affected.contains(&group) {
                    affected.push(group);
                }
            }
            let (in_place, added) = face.split_corners(edge);
            for child in [in_place, added] {
                let triple = child.map(|corner| self.topology.group_of(corner));
                for group in triple {
                    if !affected.contains(&group) {
                        affected.push(group);
                    }
                }
                new_faces.push(triple);
            }
        }
        for &vertex in &affected {
            let mut edges: Vec<(u32, u32)> = Vec::new();
            for &triangle in self.topology.incident_triangles(vertex) {
                if replaced.contains(&triangle) {
                    continue;
                }
                let Some(corners) = self.topology.triangle(triangle) else {
                    continue;
                };
                if !corners.contains(&vertex) {
                    continue;
                }
                let others: Vec<u32> = corners
                    .into_iter()
                    .filter(|&group| group != vertex)
                    .collect();
                if others.len() != 2 || others[0] == others[1] {
                    return false;
                }
                edges.push((others[0], others[1]));
            }
            for face in &new_faces {
                let occurrences = face.iter().filter(|&&group| group == vertex).count();
                if occurrences == 0 {
                    continue;
                }
                if occurrences > 1 {
                    return false;
                }
                let others: Vec<u32> = face
                    .iter()
                    .copied()
                    .filter(|&group| group != vertex)
                    .collect();
                if others[0] == others[1] {
                    return false;
                }
                edges.push((others[0], others[1]));
            }
            if !edges.is_empty() && !remesh::link_edges_are_one_fan(&edges) {
                return false;
            }
        }
        true
    }

    /// Split footprint edges past the policy threshold, longest first, within budget.
    pub(super) fn split_footprint_edges(
        &mut self,
        dab: &Dab,
        policy: &RemeshPolicy,
        journal: &mut TopoJournal,
    ) {
        let target = self.target_edge_mm(dab.radius, policy);
        let Some(target) = target else {
            return;
        };
        if target <= 1e-9 {
            return;
        }
        // Offset retired groups so growth counts only live groups added this stroke.
        let stroke_base = journal.base_groups.saturating_sub(self.stroke_retired_base);
        if policy.remaining_group_growth(
            self.live_group_count(),
            stroke_base,
            self.session_base_groups,
        ) == 0
        {
            return;
        }
        let mut region_set: HashSet<u32> = HashSet::default();
        let mut region_list: Vec<u32> = Vec::new();
        for point in &self.region_points {
            if region_set.insert(point.group) {
                region_list.push(point.group);
            }
        }
        if region_list.is_empty() {
            return;
        }
        let mut snap: HashMap<(u32, u32, u32), u32> = HashMap::default();
        for &group in &region_list {
            snap.entry(position_key(self.group_v(group)))
                .or_insert(group);
        }
        let tri_base = (self.tris.len() / 3) as u32;
        let rewired_mark = journal.rewired.len();
        let mut run = SplitRun {
            region_set,
            region_list,
            snap,
            fresh: Vec::new(),
            reused: Vec::new(),
            new_tris: Vec::new(),
            tri_base,
            rewired_mark,
        };
        for _ in 0..policy.max_densify_sweeps {
            if !self.topology_operation_open(policy, journal) {
                break;
            }
            if policy.remaining_group_growth(
                self.live_group_count(),
                stroke_base,
                self.session_base_groups,
            ) == 0
            {
                break;
            }
            let candidates = self.split_candidates(&run.region_list, policy, target);
            if candidates.is_empty() {
                break;
            }
            let mut progressed = false;
            for (_, (a, b)) in candidates {
                if !self.topology_operation_open(policy, journal) {
                    break;
                }
                if !self.topology.neighbors(a).contains(&b) {
                    continue;
                }
                if self.apply_split_candidate(dab, journal, &mut run, (a, b)) {
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
        if run.fresh.is_empty() && run.new_tris.is_empty() {
            return;
        }
        self.publish_split_footprint(journal, &mut run);
    }

    fn split_candidates(
        &self,
        region_list: &[u32],
        policy: &RemeshPolicy,
        target: f64,
    ) -> Vec<(f64, (u32, u32))> {
        let mut seen: HashSet<(u32, u32)> = HashSet::default();
        let mut candidates: Vec<(f64, (u32, u32))> = Vec::new();
        for &group in region_list {
            for &neighbor in self.topology.neighbors(group) {
                let key = if group <= neighbor {
                    (group, neighbor)
                } else {
                    (neighbor, group)
                };
                if !seen.insert(key) {
                    continue;
                }
                if !self.group_is_live(group)
                    || !self.group_is_live(neighbor)
                    || self.sheet_component.get(group as usize).copied()
                        != self.sheet_component.get(neighbor as usize).copied()
                {
                    continue;
                }
                let length = (self.group_v(group) - self.group_v(neighbor)).length();
                if !policy.should_split(length, target) {
                    continue;
                }
                candidates.push((length, key));
            }
        }
        let order = |left: &(f64, (u32, u32)), right: &(f64, (u32, u32))| {
            right
                .0
                .total_cmp(&left.0)
                .then_with(|| left.1.cmp(&right.1))
        };
        if candidates.len() > policy.max_candidates_per_dab {
            candidates.select_nth_unstable_by(policy.max_candidates_per_dab, order);
            candidates.truncate(policy.max_candidates_per_dab);
        }
        candidates.sort_unstable_by(order);
        candidates
    }

    fn apply_split_candidate(
        &mut self,
        dab: &Dab,
        journal: &mut TopoJournal,
        run: &mut SplitRun,
        ends: (u32, u32),
    ) -> bool {
        let (a, b) = ends;
        let mut sweep_new_tris = Vec::new();
        let mut sweep_fresh = Vec::new();
        let split = {
            let mut outputs = SplitOutputs {
                new_tris: &mut sweep_new_tris,
                fresh_groups: &mut sweep_fresh,
            };
            self.split_welded_edge(
                journal,
                &run.snap,
                EdgeEnds {
                    a_group: a,
                    b_group: b,
                },
                &mut outputs,
            )
        };
        let Some(split) = split else {
            return false;
        };
        self.dab_topo_ops += 1;
        run.new_tris.extend(sweep_new_tris.iter().copied());
        if sweep_fresh.is_empty() {
            run.reused.push(split);
        }
        for (fresh_group, record) in sweep_fresh {
            let position = self.group_v(fresh_group);
            run.snap
                .entry(position_key(position))
                .or_insert(fresh_group);
            if run.region_set.insert(fresh_group) {
                run.region_list.push(fresh_group);
                self.region_points.push(SurfacePoint {
                    group: fresh_group,
                    distance: (position - dab.center).length(),
                });
            }
            run.fresh.push((fresh_group, a, b, record));
        }
        if run.region_set.insert(split) {
            run.region_list.push(split);
            let position = self.group_v(split);
            self.region_points.push(SurfacePoint {
                group: split,
                distance: (position - dab.center).length(),
            });
        }
        true
    }

    fn publish_split_footprint(&mut self, journal: &mut TopoJournal, run: &mut SplitRun) {
        while (self.tri_marks.len() as u32) < self.topology.triangle_len() {
            self.tri_marks.push(0);
            self.ray_test_marks.push(0);
        }
        self.rays
            .insert_triangles(&self.verts, &self.tris, run.tri_base, self.live_tris);
        {
            let mut rewired: Vec<u32> = journal.rewired[run.rewired_mark..]
                .iter()
                .map(|item| item.tri)
                .collect();
            rewired.sort_unstable();
            rewired.dedup();
            if !rewired.is_empty() {
                self.rays
                    .update_triangles(&self.verts, &self.tris, &rewired);
            }
        }
        for &(group, a, b, record) in &run.fresh {
            let mut sum = DVec3::ZERO;
            let mut area = 0.0f64;
            for &tri in &self.topology.incident_or_empty(group) {
                let Some([x, y, z]) = self.topology.triangle(tri) else {
                    continue;
                };
                let face =
                    (self.group_v(y) - self.group_v(x)).cross(self.group_v(z) - self.group_v(x));
                sum += face;
                area += face.length() / 6.0;
            }
            let mut normal = sum.normalize_or_zero();
            if normal.length() <= 1e-12 {
                normal = (self.group_n(a) + self.group_n(b)).normalize_or_zero();
            }
            let vertex = self.topology.representative(group) as usize * 3;
            if normal.length() > 1e-12 {
                self.brush_normals[vertex] = normal.x as f32;
                self.brush_normals[vertex + 1] = normal.y as f32;
                self.brush_normals[vertex + 2] = normal.z as f32;
            }
            // Inherit the midpoint of the parents' step budgets, floored at the shortest edge.
            let inherited_budget =
                f32::midpoint(self.step_budget[a as usize], self.step_budget[b as usize]);
            let budget = inherited_budget.max(self.shortest_incident_edge(group) as f32);
            self.step_budget[group as usize] = budget;
            self.group_area[group as usize] = area as f32;
            self.brush_grid.insert(group, self.group_v(group));
            let position = self.group_v(group);
            run.snap.entry(position_key(position)).or_insert(group);
            if let Some(entry) = journal.added_verts.get_mut(record as usize) {
                entry.nrm = [
                    self.brush_normals[vertex],
                    self.brush_normals[vertex + 1],
                    self.brush_normals[vertex + 2],
                ];
                entry.ref_nrm = [
                    self.reference_normals[vertex],
                    self.reference_normals[vertex + 1],
                    self.reference_normals[vertex + 2],
                ];
                entry.budget = budget;
                entry.area = area as f32;
                entry.component = self.sheet_component[group as usize];
            }
        }
        {
            let mut changed_groups: Vec<u32> =
                run.fresh.iter().map(|(group, _, _, _)| *group).collect();
            changed_groups.extend_from_slice(&run.reused);
            let scope = self.collect_normal_scope(&changed_groups);
            self.refresh_scope_normals(&scope);
            // A rewire can change a display normal without moving the vertex.
            self.topo_touched.extend_from_slice(&scope);
            self.normal_scope = scope;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midpoint_weld_matches_signed_zero_coordinates() {
        let session = SculptSession::new(
            vec![-1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -0.0, 0.0, 0.0, 1.0, 0.0],
            vec![0, 2, 3, 2, 1, 3],
        )
        .expect("valid mesh fixture");
        assert_eq!(
            session.grid_snapped_group(DVec3::new(-0.0, 0.0, 0.0), 0, 1),
            Some(2)
        );
    }

    #[test]
    fn split_refuses_non_manifold_edge_without_partial_rewires() {
        for faces in [3u32, 9] {
            let mut verts = vec![-1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
            let mut tris = Vec::new();
            for face in 0..faces {
                let angle = f64::from(face) * std::f64::consts::TAU / f64::from(faces);
                verts.extend_from_slice(&[0.0, angle.cos() as f32, angle.sin() as f32]);
                tris.extend_from_slice(&[0, 1, face + 2]);
            }
            let mut session =
                SculptSession::new(verts.clone(), tris.clone()).expect("valid mesh fixture");
            session.start_stroke();
            let mut journal = std::mem::take(&mut session.topo_journal);
            let mut added_faces = Vec::new();
            let mut fresh_groups = Vec::new();
            let mut outputs = SplitOutputs {
                new_tris: &mut added_faces,
                fresh_groups: &mut fresh_groups,
            };
            assert_eq!(
                session.split_welded_edge(
                    &mut journal,
                    &HashMap::default(),
                    EdgeEnds {
                        a_group: 0,
                        b_group: 1,
                    },
                    &mut outputs,
                ),
                None,
                "an edge with {faces} faces must remain untouched",
            );
            assert_eq!(session.verts, verts);
            assert_eq!(session.faces(), tris);
            assert!(journal.is_empty());
            assert!(added_faces.is_empty());
            assert!(fresh_groups.is_empty());
        }
    }

    #[test]
    fn midpoint_that_rounds_onto_an_endpoint_is_refused() {
        let a = DVec3::new(1.0, 0.0, 0.0);
        let next = f64::from(f32::from_bits(1.0f32.to_bits() + 1));
        assert_eq!(midpoint_f32(a, DVec3::new(next, 0.0, 0.0)), None);
        assert_eq!(
            midpoint_f32(a, DVec3::new(1.5, 0.0, 0.0)),
            Some(DVec3::new(1.25, 0.0, 0.0))
        );
    }

    #[test]
    fn split_reuse_refuses_a_neighbor_vertex_that_would_break_manifold_links() {
        // Edge 0-1 has a third common neighbor at its midpoint: the vertex fan around it is
        // already closed, so rewiring the edge through it would create duplicate edges.
        let mut session = SculptSession::new(
            vec![
                0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, -1.0, 1.0,
            ],
            vec![0, 1, 3, 1, 0, 4, 3, 1, 2, 3, 2, 0, 0, 2, 4, 1, 4, 2],
        )
        .expect("valid bipyramid fixture");
        let existing = session.topology.group_of(2);
        session.start_stroke();
        let mut journal = std::mem::take(&mut session.topo_journal);
        let mut added_faces = Vec::new();
        let mut fresh_groups = Vec::new();
        let mut outputs = SplitOutputs {
            new_tris: &mut added_faces,
            fresh_groups: &mut fresh_groups,
        };

        let split = session.split_welded_edge(
            &mut journal,
            &HashMap::default(),
            EdgeEnds {
                a_group: 0,
                b_group: 1,
            },
            &mut outputs,
        );

        let split = split.expect("a fresh midpoint splits the edge");
        assert_ne!(split, existing, "the closed fan vertex must not be reused");
        assert_eq!(session.verts.len() / 3, 6);
        assert_eq!(session.faces().len() / 3, 8);
        assert_eq!(fresh_groups.len(), 1);
        let mut edges = HashMap::default();
        for triangle in session.faces().as_chunks::<3>().0 {
            for side in 0..3 {
                let (from, to) = (triangle[side], triangle[(side + 1) % 3]);
                let key = if from < to { (from, to) } else { (to, from) };
                *edges.entry(key).or_insert(0usize) += 1;
            }
        }
        assert!(
            edges.values().all(|&count| count == 2),
            "split children must keep every edge two-face manifold: {edges:?}"
        );
        session.topo_journal = journal;
    }
}
