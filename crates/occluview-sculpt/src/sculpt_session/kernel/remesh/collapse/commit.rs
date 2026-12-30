//! Commit edge collapse plans into mesh arrays, topology rows, and journals.

use super::{CollapsePlan, CollapseRemoval};
use crate::sculpt_session::kernel::topology_journal;
use crate::sculpt_session::{SculptSession, TopoJournal};

impl SculptSession {
    pub(super) fn commit_collapse_edge(
        &mut self,
        plan: CollapsePlan,
        journal: &mut TopoJournal,
    ) -> bool {
        self.relocate_collapsed_groups(&plan, journal);
        self.rewrite_collapsed_faces(&plan.rewires, journal);
        self.remove_collapsed_faces(&plan.removals, journal);
        let scope = self.collapsed_affected_groups(&plan);
        self.rebuild_collapsed_rows(&plan, &scope);
        self.retire_collapsed_group(&plan, &scope, journal);
        true
    }

    fn relocate_collapsed_groups(&mut self, plan: &CollapsePlan, journal: &mut TopoJournal) {
        // Relocate both slots first: later maintenance and undo read these cells.
        self.record_stroke_vertex(plan.survivor_raw);
        self.record_stroke_vertex(plan.retired_raw);
        self.set_v(plan.survivor_raw, plan.survivor_target);
        self.set_v(plan.retired_raw, plan.survivor_target);
        if let Some(material) = plan.survivor_material {
            let normal = Some(material.normal);
            self.set_group_material(journal, plan.survivor, material.point, normal);
            if self.reference_wall_mm[plan.retired as usize].is_nan() {
                self.reference_wall_mm[plan.survivor as usize] = f32::NAN;
            } else {
                self.inherit_wall_reading(plan.survivor, plan.survivor, plan.retired);
            }
        }
        self.brush_grid
            .relocate(plan.survivor, plan.survivor_target);
        self.brush_grid.relocate(plan.retired, plan.survivor_target);
    }

    fn rewrite_collapsed_faces(
        &mut self,
        rewires: &[(u32, [u32; 3], [u32; 3])],
        journal: &mut TopoJournal,
    ) {
        for (face, before, after) in rewires {
            let offset = *face as usize * 3;
            self.tris[offset..offset + 3].copy_from_slice(after);
            self.topology.rewrite_triangle(
                *face,
                [
                    self.topology.group_of(after[0]),
                    self.topology.group_of(after[1]),
                    self.topology.group_of(after[2]),
                ],
            );
            journal.push_rewire(topology_journal::TopoRewire {
                tri: *face,
                before: *before,
                after: *after,
            });
        }
    }

    fn remove_collapsed_faces(&mut self, removals: &[CollapseRemoval], journal: &mut TopoJournal) {
        for removal in removals {
            let rem_off = removal.slot as usize * 3;
            journal.push_rewire(topology_journal::TopoRewire {
                tri: removal.slot,
                before: removal.removed_corners,
                after: removal.tail_corners,
            });
            journal.push_collapse(topology_journal::TopoCollapsedSlot {
                removed: removal.slot,
                last: removal.last,
                at_removed_corners: removal.removed_corners,
                at_removed_origin: removal.at_removed_origin,
                at_last_corners: removal.tail_corners,
                at_last_origin: removal.at_last_origin,
            });
            if removal.slot != removal.last {
                self.tris[rem_off..rem_off + 3].copy_from_slice(&removal.tail_corners);
                self.topology
                    .rewrite_triangle(removal.slot, removal.tail_groups);
                self.face_origin[removal.slot as usize] = removal.at_last_origin;
            }
            let last_off = removal.last as usize * 3;
            self.tris.truncate(last_off);
            self.topology.truncate_triangles(removal.last);
            self.face_origin.truncate(removal.last as usize);
            self.tri_marks.truncate(removal.last as usize);
            self.ray_test_marks.truncate(removal.last as usize);
            self.live_tris = removal.last;
            journal.live_tris = removal.last;
        }
    }

    fn corner_groups(&self, corners: &[u32; 3]) -> [u32; 3] {
        [
            self.topology.group_of(corners[0]),
            self.topology.group_of(corners[1]),
            self.topology.group_of(corners[2]),
        ]
    }

    fn collapsed_affected_groups(&self, plan: &CollapsePlan) -> Vec<u32> {
        // The retired group joins the scope so its rows are emptied.
        let mut affected: Vec<u32> = vec![plan.retired];
        for (_, before, after) in &plan.rewires {
            for &group in self
                .corner_groups(before)
                .iter()
                .chain(self.corner_groups(after).iter())
            {
                if !affected.contains(&group) {
                    affected.push(group);
                }
            }
        }
        for removal in &plan.removals {
            for &group in self
                .corner_groups(&removal.removed_corners)
                .iter()
                .chain(self.corner_groups(&removal.tail_corners).iter())
            {
                if !affected.contains(&group) {
                    affected.push(group);
                }
            }
        }
        affected
    }

    fn rebuild_collapsed_rows(&mut self, plan: &CollapsePlan, scope: &[u32]) {
        // Every affected corner needs new rows, retired group included.
        for &group in scope {
            let mut row = self.topology.incident_or_empty(group);
            for (face, before, after) in &plan.rewires {
                let before_groups = self.corner_groups(before);
                let after_groups = self.corner_groups(after);
                if before_groups.contains(&group) && !after_groups.contains(&group) {
                    row.retain(|&t| t != *face);
                } else if after_groups.contains(&group)
                    && !before_groups.contains(&group)
                    && !row.contains(face)
                {
                    row.push(*face);
                }
            }
            for removal in &plan.removals {
                if removal.slot == removal.last {
                    row.retain(|&t| t != removal.slot);
                    continue;
                }
                let in_moved = self.corner_groups(&removal.tail_corners).contains(&group);
                // Drop both slots: the removed slot takes new content, the tail dies.
                row.retain(|&t| t != removal.slot && t != removal.last);
                if in_moved && !row.contains(&removal.slot) {
                    row.push(removal.slot);
                }
            }
            Self::set_incident_row(&mut self.topology, group, row);
        }
        Self::refresh_neighbor_rows(&mut self.topology, scope);
    }

    fn retire_collapsed_group(
        &mut self,
        plan: &CollapsePlan,
        scope: &[u32],
        journal: &mut TopoJournal,
    ) {
        self.group_retired[plan.retired as usize] = true;
        self.retired_groups += 1;
        journal.push_retired(plan.retired);
        self.topo_touched.extend_from_slice(scope);
    }
}
