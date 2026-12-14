//! Live isotropic remeshing of the surface the current dab produced.
//! A relocation lands on and is checked against the local surface it replaces.

use super::remesh::LocalSurface;
use super::*;
use crate::RemeshPolicy;

/// Maximum respace passes per dab.
const LIVE_RESPACE_PASSES: usize = 2;

/// Settle when the largest accepted move is at most 2% of the target spacing.
const LIVE_RESPACE_SETTLED_SHARE: f64 = 0.02;

/// Skip a vertex whose pull is at most 5% of the target spacing.
const LIVE_RESPACE_VERTEX_SETTLED_SHARE: f64 = 0.05;

impl SculptSession {
    /// Whether live remeshing may run: armed, journal under budget, footprint non-empty.
    pub(super) fn live_topology_open(&self) -> bool {
        self.remesh_armed && self.topo_budget_open && !self.region_points.is_empty()
    }

    /// Split, collapse and flip the footprint under one per-dab operation budget, then
    /// respace it.
    pub(super) fn isotropic_cycle(&mut self, dab: &Dab, policy: &RemeshPolicy, target: f64) {
        if !self.live_topology_open() || !(target > 0.0) {
            return;
        }
        let tolerance = Self::tolerance_for_target_mm(target);
        // Split and collapse each get up to a third of the per-dab budget; flip takes the rest.
        let share = policy.max_operations_per_dab / 3;
        let mut journal = std::mem::take(&mut self.topo_journal);
        self.begin_op_stage(share);
        self.split_footprint_edges(dab, policy, &mut journal);
        let append_base = self.live_tris;
        let region = std::mem::take(&mut self.region_points);
        self.begin_op_stage(share);
        self.collapse_footprint(
            &region,
            policy,
            target,
            append_base,
            tolerance,
            &mut journal,
        );
        self.begin_op_stage(
            policy
                .max_operations_per_dab
                .saturating_sub(self.dab_topo_ops),
        );
        self.flip_footprint(&region, policy, target, tolerance, &mut journal);
        self.end_op_stage();
        self.region_points = region;
        self.refresh_remesh_brush_normals();
        self.respace_dab(target, tolerance, &mut journal);
        self.topo_journal = journal;
        let bytes = self.topo_journal.encoded_size_words() as u64 * 4;
        self.stroke_topo_bytes = bytes;
        self.topo_budget_open = bytes < policy.max_journal_bytes_per_stroke as u64;
    }

    /// Refresh brush normals for the groups the remesh stages touched.
    /// Relaxation slides along them, so they must be current.
    fn refresh_remesh_brush_normals(&mut self) {
        if self.topo_touched.is_empty() {
            return;
        }
        let touched = std::mem::take(&mut self.topo_touched);
        let scope = self.collect_normal_scope(&touched);
        self.refresh_brush_normals_from_positions(&scope);
        self.normal_scope = scope;
        self.topo_touched = touched;
    }

    #[allow(clippy::too_many_lines)]
    /// Respace the footprint for up to two passes; each accepted vertex lands on the
    /// local star it replaces.
    fn respace_dab(&mut self, target_mm: f64, tolerance: f64, journal: &mut TopoJournal) {
        if self.region_points.is_empty() {
            return;
        }
        let inside_stamp = self.next_selection_stamp();
        let mut groups: Vec<u32> = Vec::with_capacity(self.region_points.len());
        for index in 0..self.region_points.len() {
            let group = self.region_points[index].group;
            if self.selection_stamp[group as usize] != inside_stamp {
                self.selection_stamp[group as usize] = inside_stamp;
                groups.push(group);
            }
        }
        groups.sort_unstable();
        let settled_scale = if target_mm.is_finite() && target_mm > 0.0 {
            target_mm * LIVE_RESPACE_SETTLED_SHARE
        } else {
            0.0
        };
        let vertex_settled = if target_mm.is_finite() && target_mm > 0.0 {
            target_mm * LIVE_RESPACE_VERTEX_SETTLED_SHARE
        } else {
            0.0
        };
        let mut star = LocalSurface::new();
        for _pass in 0..LIVE_RESPACE_PASSES {
            let mut steps: Vec<(u32, DVec3)> = Vec::with_capacity(groups.len());
            {
                let surface = LiveSpacing { session: &*self };
                for &group in &groups {
                    // Same live-group domain as collapse and flip.
                    if !self.group_is_live(group) {
                        continue;
                    }
                    if self.group_is_boundary(group) {
                        continue;
                    }
                    let neighbors = self.topology.neighbors(group);
                    if neighbors.len() < 2
                        || neighbors
                            .iter()
                            .any(|&n| self.selection_stamp[n as usize] != inside_stamp)
                    {
                        continue;
                    }
                    let Some(target) =
                        crate::tangential_respace_target(&surface, group, crate::RESPACE_GAIN, 1.0)
                    else {
                        continue;
                    };
                    if (target - self.group_v(group)).length() <= vertex_settled {
                        continue;
                    }
                    steps.push((group, target));
                }
            }
            let mut largest_pull = 0.0f64;
            let mut pass_moved = 0usize;
            for (group, target) in steps {
                let here = self.group_v(group);
                let target = self.clamp_step_at(group, here, target);
                // Land on the star the vertex slides across.
                if !self.fill_local_surface(&[group], &mut star) {
                    continue;
                }
                let Some((landing, off_surface)) = star.nearest(target) else {
                    continue;
                };
                if off_surface > tolerance {
                    continue;
                }
                let target = stored_position(landing);
                let step = (target - here).length();
                if step <= 1e-12 {
                    continue;
                }
                // A step within tolerance keeps each new face on the star it replaces.
                let covered = step <= tolerance;
                let mut safe = true;
                for &tri in self.topology.incident_triangles(group) {
                    let Some(triple) = self.topology.triangle(tri) else {
                        continue;
                    };
                    let mut candidate = [DVec3::ZERO; 3];
                    let mut baseline = [DVec3::ZERO; 3];
                    for (i, &corner) in triple.iter().enumerate() {
                        candidate[i] = if corner == group {
                            target
                        } else {
                            self.group_v(corner)
                        };
                        baseline[i] = self.group_v(corner);
                    }
                    if !Self::triangle_final_is_safe(baseline, candidate)
                        || (!covered && !star.covers(candidate, tolerance, Some(tri)))
                    {
                        safe = false;
                        break;
                    }
                }
                if !safe {
                    continue;
                }
                let material = self.star_material(group, target);
                self.write_group_position(group, target);
                if let Some(material) = material {
                    self.set_group_material(journal, group, material);
                }
                pass_moved += 1;
                largest_pull = largest_pull.max(step);
            }
            if pass_moved == 0 || largest_pull <= settled_scale {
                break;
            }
            // Refresh the footprint before the next pass derives tangential directions.
            let touched = self.collect_normal_scope(&groups);
            self.refresh_brush_normals_from_positions(&touched);
            self.normal_scope = touched;
        }
    }
}

struct LiveSpacing<'a> {
    session: &'a SculptSession,
}

impl crate::RespaceSurface for LiveSpacing<'_> {
    fn respace_position(&self, vertex: u32) -> DVec3 {
        self.session.group_v(vertex)
    }

    fn respace_normal(&self, vertex: u32) -> DVec3 {
        self.session.group_n(vertex)
    }

    fn respace_neighbors(&self, vertex: u32) -> &[u32] {
        self.session.topology.neighbors(vertex)
    }
}
