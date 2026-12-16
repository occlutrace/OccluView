//! Per-dab upkeep of ray buckets, step budgets, normal caches and the dirty list.

use glam::{DVec3, Vec3};
use occluview_geometry::{average_duplicate_normal_group, facet_contributes_normal};

use crate::SurfaceTopology;
#[cfg(feature = "parallel")]
use crate::sculpt_session::PAR_FLOOR;
use crate::sculpt_session::SculptSession;

const NO_FACE_SLOT: u32 = u32::MAX;

impl SculptSession {
    /// Post-dab upkeep for the dab footprint and its one-ring normal neighbors;
    /// returns the sorted dirty vertices.
    pub(super) fn after_dab_maintenance(&mut self) -> Vec<u32> {
        let mut changed = std::mem::take(&mut self.region_candidates);
        changed.clear();
        for index in 0..self.dab_groups.len() {
            let group = self.dab_groups[index];
            let pre = self.pre_pos[group as usize];
            let rep = self.topology.representative(group) as usize * 3;
            if self.verts[rep] != pre[0]
                || self.verts[rep + 1] != pre[1]
                || self.verts[rep + 2] != pre[2]
            {
                changed.push(group);
            }
        }
        if changed.is_empty() && self.topo_touched.is_empty() {
            self.region_candidates = changed;
            return Vec::new();
        }
        // Collapses shorten the face list, so the ids past its end leave the grid first.
        if self.rays.triangle_cells.len() > self.live_tris as usize {
            self.rays.drop_triangles(self.live_tris);
        }
        // Pure rewires move no vertex, so the snapshot compare above misses them.
        let topo_groups = std::mem::take(&mut self.topo_touched);
        if !topo_groups.is_empty() {
            let topo_tri_generation = self.next_tri_stamp();
            let mut topo_triangles: Vec<u32> = Vec::new();
            for &group in &topo_groups {
                for &triangle in self.topology.incident_triangles(group) {
                    if self.tri_marks[triangle as usize] != topo_tri_generation {
                        self.tri_marks[triangle as usize] = topo_tri_generation;
                        topo_triangles.push(triangle);
                    }
                }
            }
            if !topo_triangles.is_empty() {
                self.rays
                    .update_triangles(&self.verts, &self.tris, &topo_triangles);
            }
        }
        let dirty_generation = self.next_tri_stamp();
        let mut dirty = std::mem::take(&mut self.dab_dirty_triangles);
        dirty.clear();
        for &group in changed.iter().chain(topo_groups.iter()) {
            for &triangle in self.topology.incident_triangles(group) {
                if self.tri_marks[triangle as usize] != dirty_generation {
                    self.tri_marks[triangle as usize] = dirty_generation;
                    dirty.push(triangle);
                }
            }
        }
        dirty.sort_unstable();
        dirty.dedup();
        self.dab_dirty_triangles = dirty;
        self.normal_scope = self.respan_changed_triangles(&changed);
        let mut scope_seed = changed.clone();
        scope_seed.extend_from_slice(&topo_groups);
        let scope = self.collect_normal_scope(&scope_seed);
        self.refresh_step_budget(&scope);
        self.refresh_scope_normals(&scope);
        let mut dirty_vertices: Vec<u32> = Vec::with_capacity(scope.len() * 2);
        for &group in &scope {
            dirty_vertices.extend_from_slice(self.topology.members(group));
        }
        self.normal_scope = scope;
        self.region_candidates = changed;
        dirty_vertices.sort_unstable();
        dirty_vertices
    }

    /// Update ray spans for triangles incident to `changed` whose cell span moved;
    /// returns the changed triangle ids.
    fn respan_changed_triangles(&mut self, changed: &[u32]) -> Vec<u32> {
        let tri_generation = self.next_tri_stamp();
        let mut respan_triangles = std::mem::take(&mut self.normal_scope);
        respan_triangles.clear();
        for &group in changed {
            for &triangle in self.topology.incident_triangles(group) {
                if self.tri_marks[triangle as usize] != tri_generation {
                    self.tri_marks[triangle as usize] = tri_generation;
                    let Some(corners) = self.topology.triangle(triangle) else {
                        continue;
                    };
                    let old_span = self.rays.span_for_points(
                        self.pre_group(corners[0]),
                        self.pre_group(corners[1]),
                        self.pre_group(corners[2]),
                    );
                    let new_span = self.rays.span_for_points(
                        self.group_v(corners[0]),
                        self.group_v(corners[1]),
                        self.group_v(corners[2]),
                    );
                    if new_span != old_span {
                        respan_triangles.push(triangle);
                    }
                }
            }
        }
        if !respan_triangles.is_empty() {
            respan_triangles.sort_unstable();
            // Re-stamp only the triangles whose span changed; the cell size stays
            // fixed for the session.
            self.rays
                .update_triangles(&self.verts, &self.tris, &respan_triangles);
        }
        respan_triangles
    }

    pub(in crate::sculpt_session) fn collect_normal_scope(&mut self, groups: &[u32]) -> Vec<u32> {
        let generation = self.next_stamp();
        let mut scope = std::mem::take(&mut self.normal_scope);
        scope.clear();
        for &group in groups {
            if self.group_stamp[group as usize] != generation {
                self.group_stamp[group as usize] = generation;
                scope.push(group);
            }
            let neighbors = self.topology.neighbors(group);
            for &neighbor in neighbors {
                if self.group_stamp[neighbor as usize] != generation {
                    self.group_stamp[neighbor as usize] = generation;
                    scope.push(neighbor);
                }
            }
        }
        scope
    }

    /// Recompute face, brush and display normals for `scope` and clear the normal face slots again.
    pub(in crate::sculpt_session) fn refresh_scope_normals(&mut self, scope: &[u32]) {
        if scope.is_empty() {
            return;
        }
        self.prepare_normal_faces(scope);
        self.refresh_brush_normals_from_cache(scope);
        self.refresh_cached_display_scope_normals(scope);
        self.clear_normal_face_slots();
    }

    fn prepare_normal_faces(&mut self, scope: &[u32]) {
        self.normal_triangles.clear();
        let generation = self.next_tri_stamp();
        for &group in scope {
            for &triangle in self.topology.incident_triangles(group) {
                let index = triangle as usize;
                if self.tri_marks[index] != generation {
                    self.tri_marks[index] = generation;
                    self.normal_triangles.push(triangle);
                }
            }
        }
        self.compute_normal_face_data();
        self.normal_face_slots
            .resize(self.tris.len() / 3, NO_FACE_SLOT);
        for (slot, &triangle) in self.normal_triangles.iter().enumerate() {
            self.normal_face_slots[triangle as usize] = slot as u32;
        }
    }

    fn compute_normal_face_data(&mut self) {
        self.normal_group_faces
            .resize(self.normal_triangles.len(), DVec3::ZERO);
        self.normal_display_faces
            .resize(self.normal_triangles.len(), Vec3::ZERO);
        let topology = &self.topology;
        let positions = &self.verts;
        let triangles = &self.tris;
        #[cfg(feature = "parallel")]
        if self.normal_triangles.len() >= PAR_FLOOR {
            use rayon::prelude::*;
            self.normal_group_faces
                .par_iter_mut()
                .zip(self.normal_display_faces.par_iter_mut())
                .zip(self.normal_triangles.par_iter())
                .for_each(|((group_face, display_face), &triangle)| {
                    (*group_face, *display_face) =
                        normal_face_data(topology, positions, triangles, triangle);
                });
            return;
        }
        for ((group_face, display_face), &triangle) in self
            .normal_group_faces
            .iter_mut()
            .zip(&mut self.normal_display_faces)
            .zip(&self.normal_triangles)
        {
            (*group_face, *display_face) =
                normal_face_data(topology, positions, triangles, triangle);
        }
    }

    fn clear_normal_face_slots(&mut self) {
        for &triangle in &self.normal_triangles {
            self.normal_face_slots[triangle as usize] = NO_FACE_SLOT;
        }
    }

    fn refresh_brush_normals_from_cache(&mut self, scope: &[u32]) {
        #[cfg(feature = "parallel")]
        if scope.len() >= PAR_FLOOR {
            use rayon::prelude::*;
            let mut computed = std::mem::take(&mut self.normal_scratch);
            computed.resize(scope.len(), (0.0, None));
            computed
                .par_iter_mut()
                .zip(scope.par_iter())
                .for_each(|(slot, &group)| *slot = self.cached_brush_normal(group));
            self.publish_brush_normals(scope, &computed);
            self.normal_scratch = computed;
            return;
        }
        let computed: Vec<(f32, Option<DVec3>)> = scope
            .iter()
            .map(|&group| self.cached_brush_normal(group))
            .collect();
        self.publish_brush_normals(scope, &computed);
    }

    fn cached_brush_normal(&self, group: u32) -> (f32, Option<DVec3>) {
        let mut sum = DVec3::ZERO;
        let mut area = 0.0f64;
        for &triangle in self.topology.incident_triangles(group) {
            let slot = self.normal_face_slots[triangle as usize];
            if slot == NO_FACE_SLOT {
                continue;
            }
            let face = self.normal_group_faces[slot as usize];
            sum += face;
            area += face.length() / 6.0;
        }
        let normal = sum.normalize_or_zero();
        (area as f32, (normal.length() > 1e-12).then_some(normal))
    }

    /// Area-weighted brush normal of `group`; `None` when its faces cancel.
    fn brush_normal_from_positions(&self, group: u32) -> (f32, Option<DVec3>) {
        let mut sum = DVec3::ZERO;
        let mut area = 0.0f64;
        for &triangle in self.topology.incident_triangles(group) {
            let Some([a, b, c]) = self.topology.triangle(triangle) else {
                continue;
            };
            let origin = self.group_v(a);
            let face = (self.group_v(b) - origin).cross(self.group_v(c) - origin);
            sum += face;
            area += face.length() / 6.0;
        }
        let normal = sum.normalize_or_zero();
        (area as f32, (normal.length() > 1e-12).then_some(normal))
    }

    fn publish_brush_normals(&mut self, scope: &[u32], computed: &[(f32, Option<DVec3>)]) {
        for (&group, &(area, normal)) in scope.iter().zip(computed) {
            self.group_area[group as usize] = area;
            let Some(normal) = normal else {
                continue;
            };
            for &vertex in self.topology.members(group) {
                let offset = vertex as usize * 3;
                self.brush_normals[offset..offset + 3].copy_from_slice(&[
                    normal.x as f32,
                    normal.y as f32,
                    normal.z as f32,
                ]);
            }
        }
    }

    fn refresh_cached_display_scope_normals(&mut self, scope: &[u32]) {
        self.clear_scope_display_normals(scope);
        self.accumulate_scope_display_face_normals(scope);
        self.normalize_and_average_scope_display_normals(scope);
    }

    fn clear_scope_display_normals(&mut self, scope: &[u32]) {
        self.display_normals.resize(self.verts.len(), 0.0);
        for &group in scope {
            for &vertex in self.topology.members(group) {
                let offset = vertex as usize * 3;
                self.display_normals[offset..offset + 3].fill(0.0);
            }
        }
    }

    fn accumulate_scope_display_face_normals(&mut self, scope: &[u32]) {
        let topology = &self.topology;
        let triangles = &self.tris;
        let face_slots = &self.normal_face_slots;
        let face_normals = &self.normal_display_faces;
        for &group in scope {
            for &triangle in topology.incident_triangles(group) {
                let offset = triangle as usize * 3;
                let Some(raw) = triangles.get(offset..offset + 3) else {
                    continue;
                };
                let face_slot = face_slots[triangle as usize];
                if face_slot == NO_FACE_SLOT {
                    continue;
                }
                let face = face_normals[face_slot as usize];
                for &vertex in raw {
                    if topology.group_of(vertex) != group {
                        continue;
                    }
                    let offset = vertex as usize * 3;
                    self.display_normals[offset] += face.x;
                    self.display_normals[offset + 1] += face.y;
                    self.display_normals[offset + 2] += face.z;
                }
            }
        }
    }

    fn normalize_and_average_scope_display_normals(&mut self, scope: &[u32]) {
        let topology = &self.topology;
        let brush_normals = &self.brush_normals;
        let display_normals = &mut self.display_normals;
        let member_normals = &mut self.normal_member_output;
        for &group in scope {
            let members = topology.members(group);
            for &vertex in members {
                let offset = vertex as usize * 3;
                let normal = Vec3::new(
                    display_normals[offset],
                    display_normals[offset + 1],
                    display_normals[offset + 2],
                )
                .normalize_or_zero();
                // A zero display normal has no shading direction; fall back to the brush normal.
                let normal = if normal.length_squared() > f32::EPSILON {
                    normal
                } else {
                    brush_normals
                        .get(offset..offset + 3)
                        .map_or(Vec3::ZERO, |normal| {
                            Vec3::new(normal[0], normal[1], normal[2]).normalize_or_zero()
                        })
                };
                display_normals[offset..offset + 3].copy_from_slice(&normal.to_array());
            }
            member_normals.resize(members.len(), Vec3::ZERO);
            let member_normals = &mut member_normals[..members.len()];
            member_normals.fill(Vec3::ZERO);
            average_duplicate_normal_group(
                members.len(),
                |slot| {
                    let offset = members[slot] as usize * 3;
                    Vec3::new(
                        display_normals[offset],
                        display_normals[offset + 1],
                        display_normals[offset + 2],
                    )
                },
                member_normals,
            );
            for (slot, &vertex) in members.iter().enumerate() {
                let offset = vertex as usize * 3;
                let own = Vec3::new(
                    display_normals[offset],
                    display_normals[offset + 1],
                    display_normals[offset + 2],
                );
                let normal = if member_normals[slot].length_squared() > f32::EPSILON {
                    member_normals[slot]
                } else {
                    own
                };
                display_normals[offset..offset + 3].copy_from_slice(&normal.to_array());
            }
        }
    }

    pub(super) fn refresh_brush_normals_from_positions(&mut self, scope: &[u32]) {
        #[cfg(feature = "parallel")]
        if scope.len() >= PAR_FLOOR {
            use rayon::prelude::*;
            let mut computed = std::mem::take(&mut self.normal_scratch);
            computed.resize(scope.len(), (0.0, None));
            computed
                .par_iter_mut()
                .zip(scope.par_iter())
                .for_each(|(slot, &group)| *slot = self.brush_normal_from_positions(group));
            self.publish_brush_normals(scope, &computed);
            self.normal_scratch = computed;
            return;
        }
        for &group in scope {
            let (area, normal) = self.brush_normal_from_positions(group);
            self.group_area[group as usize] = area;
            let Some(normal) = normal else {
                continue;
            };
            for &vertex in self.topology.members(group) {
                let offset = vertex as usize * 3;
                self.brush_normals[offset..offset + 3].copy_from_slice(&[
                    normal.x as f32,
                    normal.y as f32,
                    normal.z as f32,
                ]);
            }
        }
    }

    /// Area in square millimeters per group: each triangle adds one third of its
    /// area to every corner group.
    pub(in crate::sculpt_session) fn compute_all_group_areas(&self) -> Vec<f32> {
        let mut areas = vec![0.0f32; self.topology.group_count()];
        for t in self.tris.as_chunks::<3>().0 {
            let (a, b, c) = (self.v(t[0]), self.v(t[1]), self.v(t[2]));
            let area = (b - a).cross(c - a).length() as f32 / 6.0;
            for &vi in t {
                let group = self.topology.group_of(vi) as usize;
                areas[group] += area;
            }
        }
        areas
    }
}

/// Edge cross products of one triangle at welded and raw corner positions; the
/// display product is zero for a sliver.
fn normal_face_data(
    topology: &SurfaceTopology,
    positions: &[f32],
    triangles: &[u32],
    triangle: u32,
) -> (DVec3, Vec3) {
    let Some(groups) = topology.triangle(triangle) else {
        return (DVec3::ZERO, Vec3::ZERO);
    };
    let group_position = |group: u32| {
        let offset = topology.representative(group) as usize * 3;
        DVec3::new(
            f64::from(positions[offset]),
            f64::from(positions[offset + 1]),
            f64::from(positions[offset + 2]),
        )
    };
    let a = group_position(groups[0]);
    let group_face = (group_position(groups[1]) - a).cross(group_position(groups[2]) - a);
    let offset = triangle as usize * 3;
    let Some(raw) = triangles.get(offset..offset + 3) else {
        return (group_face, Vec3::ZERO);
    };
    let raw_position = |vertex: u32| {
        let offset = vertex as usize * 3;
        positions
            .get(offset..offset + 3)
            .map(|point| Vec3::new(point[0], point[1], point[2]))
    };
    let (Some(a), Some(b), Some(c)) = (
        raw_position(raw[0]),
        raw_position(raw[1]),
        raw_position(raw[2]),
    ) else {
        return (group_face, Vec3::ZERO);
    };
    let display_face = (b - a).cross(c - a);
    let longest_edge_sq = (b - a)
        .length_squared()
        .max((c - b).length_squared())
        .max((a - c).length_squared());
    let display_face = if display_face.is_finite()
        && facet_contributes_normal(longest_edge_sq, display_face.length_squared())
    {
        display_face
    } else {
        Vec3::ZERO
    };
    (group_face, display_face)
}
