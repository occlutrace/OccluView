//! Smooth brush: one area-weighted height field over the footprint, with the
//! outside ring held and a whole-field commit that carries blocked faces.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, VecDeque};

use glam::DVec3;

use crate::hash::{FxHashMap, FxHashSet};
use crate::sculpt_session::{BrushMode, Dab, SculptSession, SurfacePoint, stored_position};

const SMOOTH_RESPONSE_RATE: f64 = 22.0;

const MAX_DAB_DISPLACEMENT_MM: f64 = 0.2;

/// Tries one field gets before it commits nothing.
const FIELD_ATTEMPTS: usize = 12;

/// The first blocked tries carry each blocked patch along with the stroke.
const CARRY_ATTEMPTS: usize = 5;

/// From this try on, a blocked vertex keeps its place.
const PIN_FROM: usize = 7;

struct SmoothField {
    slots: FxHashMap<u32, usize>,
    offsets: Vec<DVec3>,
    targets: Vec<DVec3>,
    faces: Vec<u32>,
}

struct SmoothPatch {
    vertices: Vec<u32>,
    faces: Vec<[u32; 3]>,
    selection: Vec<(u32, f64)>,
    positions: Vec<DVec3>,
}

#[derive(Default)]
struct PatchBuilder {
    slot_of: FxHashMap<u32, u32>,
    vertices: Vec<u32>,
    faces: Vec<[u32; 3]>,
    face_seen: FxHashSet<u32>,
}

impl PatchBuilder {
    fn add_group(&mut self, session: &SculptSession, group: u32) {
        for &triangle in session.topology.incident_triangles(group) {
            self.add_face(session, triangle);
        }
    }

    fn add_face(&mut self, session: &SculptSession, triangle: u32) {
        if !self.face_seen.insert(triangle) {
            return;
        }
        let Some(corners) = session.topology.triangle(triangle) else {
            return;
        };
        if corners[0] == corners[1] || corners[1] == corners[2] || corners[2] == corners[0] {
            return;
        }
        let mut local = [0u32; 3];
        for (slot, &corner) in local.iter_mut().zip(&corners) {
            *slot = self.slot(corner);
        }
        self.faces.push(local);
    }

    fn slot(&mut self, corner: u32) -> u32 {
        if let Some(&index) = self.slot_of.get(&corner) {
            return index;
        }
        let index = self.vertices.len() as u32;
        self.slot_of.insert(corner, index);
        self.vertices.push(corner);
        index
    }
}

impl SmoothPatch {
    fn build(session: &SculptSession, free: &[(u32, f64)]) -> Option<Self> {
        let mut builder = PatchBuilder::default();
        for &(group, _) in free {
            builder.add_group(session, group);
        }
        if builder.faces.is_empty() {
            return None;
        }
        let positions: Vec<DVec3> = builder
            .vertices
            .iter()
            .map(|&group| session.group_v(group))
            .collect();
        let mut selection: Vec<(u32, f64)> = free
            .iter()
            .filter_map(|&(group, share)| {
                builder
                    .slot_of
                    .get(&group)
                    .map(|&slot| (slot, share.clamp(0.0, 1.0)))
            })
            .collect();
        selection.sort_unstable_by_key(|&(slot, _)| slot);
        Some(Self {
            vertices: builder.vertices,
            faces: builder.faces,
            selection,
            positions,
        })
    }
}

impl SmoothField {
    fn new(session: &SculptSession, steps: &[(u32, DVec3, DVec3)], share: f64) -> Self {
        let mut slots = FxHashMap::default();
        for (slot, &(group, _, _)) in steps.iter().enumerate() {
            slots.insert(group, slot);
        }
        let offsets = steps.iter().map(|&(_, _, step)| step * share).collect();
        let mut seen = FxHashSet::default();
        let mut faces = Vec::new();
        for &(group, _, _) in steps {
            for &face in session.topology.incident_triangles(group) {
                if seen.insert(face) {
                    faces.push(face);
                }
            }
        }
        Self {
            slots,
            offsets,
            targets: vec![DVec3::ZERO; steps.len()],
            faces,
        }
    }

    fn slot(&self, group: u32) -> Option<usize> {
        self.slots.get(&group).copied()
    }

    fn refresh_targets(&mut self, steps: &[(u32, DVec3, DVec3)]) {
        for (slot, &(_, current, _)) in steps.iter().enumerate() {
            self.targets[slot] = stored_position(current + self.offsets[slot]);
        }
    }
}

impl SculptSession {
    /// Select the smooth footprint by lateral distance to the patch axis, across folds.
    pub(super) fn build_smooth_region(&mut self, seed_triangle: u32, dab: &Dab) {
        let sheet_normal = self.triangle_normal(seed_triangle);
        self.build_region(seed_triangle, dab.center, dab.radius, sheet_normal);
        let mut axis = self
            .smooth_region_axis(&self.region_points)
            .or_else(|| self.triangle_normal(seed_triangle))
            .unwrap_or(DVec3::Z)
            .normalize_or_zero();
        if axis.length_squared() <= 1e-24 {
            return;
        }
        for _ in 0..2 {
            let points = self.smooth_planar_region(seed_triangle, dab, axis);
            if points.is_empty() {
                break;
            }
            self.region_points = points;
            if let Some(next) = self.smooth_region_axis(&self.region_points) {
                axis = next.normalize_or_zero();
            }
        }
        self.region_points.sort_unstable_by_key(|point| point.group);
    }

    fn smooth_planar_region(
        &mut self,
        seed_triangle: u32,
        dab: &Dab,
        axis: DVec3,
    ) -> Vec<SurfacePoint> {
        let Some(corners) = self.topology.triangle(seed_triangle) else {
            return Vec::new();
        };
        let stamp = self.next_stamp();
        let mut queue = VecDeque::new();
        let mut seeds = corners;
        seeds.sort_unstable();
        for group in seeds {
            if self.group_is_live(group) && self.group_stamp[group as usize] != stamp {
                self.group_stamp[group as usize] = stamp;
                queue.push_back(group);
            }
        }
        let mut points = Vec::new();
        while let Some(group) = queue.pop_front() {
            let offset = self.group_v(group) - dab.center;
            let lateral = offset - axis * offset.dot(axis);
            let distance = lateral.length();
            if !(distance <= dab.radius) {
                continue;
            }
            points.push(SurfacePoint { group, distance });
            for &neighbor in self.topology.neighbors(group) {
                if self.group_is_live(neighbor) && self.group_stamp[neighbor as usize] != stamp {
                    self.group_stamp[neighbor as usize] = stamp;
                    queue.push_back(neighbor);
                }
            }
        }
        points.sort_unstable_by_key(|point| point.group);
        points
    }

    fn smooth_region_axis(&self, region: &[SurfacePoint]) -> Option<DVec3> {
        let mut seen = FxHashSet::default();
        let mut normal = DVec3::ZERO;
        for point in region {
            for &triangle in self.topology.incident_triangles(point.group) {
                if !seen.insert(triangle) {
                    continue;
                }
                let Some(corners) = self.topology.triangle(triangle) else {
                    continue;
                };
                let [a, b, c] = corners.map(|group| self.group_v(group));
                normal += (b - a).cross(c - a);
            }
        }
        let unit = normal.normalize_or_zero();
        (unit.length_squared() > 1e-24).then_some(unit)
    }

    pub(super) fn dab_smooth(&mut self, dab: &Dab, region: &[SurfacePoint]) {
        let mut weighted = std::mem::take(&mut self.weights);
        weighted.clear();
        let pointer = self.pointer_sheet_axis().normalize_or_zero();
        let mut axis_hint = self
            .smooth_region_axis(region)
            .unwrap_or(pointer)
            .normalize_or_zero();
        if pointer.length_squared() > 1e-24 && axis_hint.dot(pointer) < 0.0 {
            axis_hint = -axis_hint;
        }
        for point in region {
            let group = point.group;
            if !self.group_is_live(group) {
                continue;
            }
            let position = self.group_v(group);
            let offset = position - dab.center;
            let lateral = if axis_hint.length_squared() > 1e-24 {
                offset - axis_hint * offset.dot(axis_hint)
            } else {
                offset
            };
            let distance = lateral.length();
            let stamp = if self.path_is_active() {
                self.path_mean_stamp(position, dab.radius)
            } else {
                Self::tip_weight_or_zero(
                    self.brush_tip.stamp(),
                    lateral,
                    distance,
                    self.dab_axis,
                    dab.radius,
                )
            };
            if !(stamp > 0.0) {
                continue;
            }
            let weight = stamp * self.sheet_share_along(group, axis_hint);
            if weight > 0.0 {
                weighted.push((group, weight));
            }
        }
        let strength = dab.strength.clamp(0.0, 1.0);
        if weighted.is_empty() || !(dab.radius > 0.0) || !(self.dab_dose > 0.0) || !(strength > 0.0)
        {
            self.weights = weighted;
            return;
        }
        let free = self.smooth_free_groups(&weighted);
        if free.is_empty() {
            self.weights = weighted;
            return;
        }
        let Some(patch) = SmoothPatch::build(self, &free) else {
            self.weights = weighted;
            return;
        };
        let free_group = free[0].0;
        let Some((axis, facing)) = self.smooth_patch_axis(&patch, free_group) else {
            self.weights = weighted;
            return;
        };
        let smooth_scale = crate::smoothing_scale_mm(dab.radius, 1.0);
        // The time share scales the dose before the response curve, as OccluTrace
        // does: short dabs add up to more than one long one.
        let dose = SMOOTH_RESPONSE_RATE * strength * self.dab_dose;
        let blend = dose / (1.0 + dose);
        if !(blend > 0.0) || !(smooth_scale > 0.0) {
            self.weights = weighted;
            return;
        }
        let steps = self.smooth_steps(&patch, axis, blend, smooth_scale);
        let cap = MAX_DAB_DISPLACEMENT_MM.min(dab.radius * 0.15) * self.dab_dose;
        if !steps.is_empty() && cap > 0.0 {
            self.commit_smoothing_field(&steps, cap, facing);
        } else {
            self.proposals.clear();
        }
        self.weights = weighted;
    }

    fn smooth_free_groups(&self, weighted: &[(u32, f64)]) -> Vec<(u32, f64)> {
        let mut free: Vec<(u32, f64)> = weighted
            .iter()
            .copied()
            .filter(|&(group, weight)| {
                weight > 0.0 && self.group_is_live(group) && !self.group_is_boundary(group)
            })
            .collect();
        free.sort_unstable_by_key(|&(group, _)| group);
        free
    }

    fn smooth_patch_axis(
        &self,
        patch: &SmoothPatch,
        fallback_group: u32,
    ) -> Option<(DVec3, Option<DVec3>)> {
        let mut area_normal = DVec3::ZERO;
        for &[a, b, c] in &patch.faces {
            let pa = patch.positions[a as usize];
            let pb = patch.positions[b as usize];
            let pc = patch.positions[c as usize];
            area_normal += (pb - pa).cross(pc - pa);
        }
        let patch_normal = area_normal.normalize_or_zero();
        let pointer = self.pointer_sheet_axis().normalize_or_zero();
        let oriented = if patch_normal.length_squared() > 1e-24 {
            if pointer.length_squared() > 1e-24 && patch_normal.dot(pointer) < 0.0 {
                -patch_normal
            } else {
                patch_normal
            }
        } else {
            DVec3::ZERO
        };
        let facing = (oriented.length_squared() > 1e-24).then_some(oriented);
        let axis = facing.unwrap_or_else(|| {
            if pointer.length_squared() > 1e-24 {
                pointer
            } else {
                self.group_n(fallback_group).normalize_or_zero()
            }
        });
        (axis.length_squared() > 1e-24).then_some((axis, facing))
    }

    fn smooth_steps(
        &mut self,
        patch: &SmoothPatch,
        axis: DVec3,
        blend: f64,
        smooth_scale: f64,
    ) -> Vec<(u32, DVec3, DVec3)> {
        let deltas = crate::smooth_height_field(
            &patch.positions,
            &patch.faces,
            &patch.selection,
            axis,
            smooth_scale * smooth_scale,
            &mut self.height_fairing,
        );
        let mut steps: Vec<(u32, DVec3, DVec3)> = deltas
            .iter()
            .map(|&(slot, height)| {
                let slot = slot as usize;
                let step = axis * (height * blend);
                (patch.vertices[slot], patch.positions[slot], step)
            })
            .collect();
        steps.sort_unstable_by_key(|&(group, _, _)| group);
        steps
    }

    fn commit_smoothing_field(
        &mut self,
        steps: &[(u32, DVec3, DVec3)],
        cap: f64,
        facing: Option<DVec3>,
    ) {
        let longest = steps
            .iter()
            .map(|&(_, _, step)| step.length())
            .fold(0.0_f64, f64::max);
        if !(longest > 1e-6) || !(cap > 0.0) {
            self.proposals.clear();
            return;
        }
        let share = (cap / longest).min(1.0);
        let mut field = SmoothField::new(self, steps, share);
        let proposals = self.resolve_smoothing_field(steps, facing, cap, &mut field);
        if !proposals.is_empty() {
            self.commit_even_layer(&proposals, BrushMode::Smooth);
        }
        self.proposals = proposals;
    }

    fn resolve_smoothing_field(
        &self,
        steps: &[(u32, DVec3, DVec3)],
        facing: Option<DVec3>,
        cap: f64,
        field: &mut SmoothField,
    ) -> Vec<(u32, DVec3)> {
        let mut carried: BTreeSet<u32> = BTreeSet::new();
        for attempt in 0..FIELD_ATTEMPTS {
            field.refresh_targets(steps);
            let blocked = self.blocked_smoothing_faces(facing, field);
            if blocked.is_empty() {
                let mut proposals = Vec::new();
                for (slot, &(group, current, _)) in steps.iter().enumerate() {
                    let target = field.targets[slot];
                    if (target - current).length() > 1e-6 {
                        proposals.push((group, target));
                    }
                }
                return proposals;
            }
            let blend = (cap * 4.0).max(0.15);
            if attempt < CARRY_ATTEMPTS {
                carried.extend(blocked);
                self.carry_blocked_field(&carried, blend, field);
            } else {
                self.fade_blocked_field(&blocked, blend, attempt >= PIN_FROM, field);
            }
        }
        Vec::new()
    }

    fn blocked_smoothing_faces(&self, facing: Option<DVec3>, field: &SmoothField) -> BTreeSet<u32> {
        let mut blocked = BTreeSet::new();
        for &face in &field.faces {
            let Some(corners) = self.topology.triangle(face) else {
                continue;
            };
            let before = corners.map(|group| self.group_v(group));
            let after = corners.map(|group| {
                field
                    .slot(group)
                    .map_or_else(|| self.group_v(group), |slot| field.targets[slot])
            });
            if before == after {
                continue;
            }
            let folded = facing.is_some_and(|axis| {
                let prior = crate::sculpt_session::triangle_cross(before);
                let candidate = crate::sculpt_session::triangle_cross(after);
                let old = prior.dot(axis);
                let next = candidate.dot(axis);
                (old > 1e-12 && next < old * 0.05)
                    || self.reference_face_cross(face).is_some_and(|reference| {
                        !preserves_orientation(reference, prior, candidate)
                    })
            });
            if folded
                || !Self::triangle_final_is_safe(before, after)
                || self.folds_smoothing_neighbour(face, &before, &after, field)
            {
                blocked.extend(corners);
            }
        }
        blocked
    }

    fn folds_smoothing_neighbour(
        &self,
        face: u32,
        before: &[DVec3; 3],
        after: &[DVec3; 3],
        field: &SmoothField,
    ) -> bool {
        let Some(corners) = self.topology.triangle(face) else {
            return false;
        };
        let folded = |a: DVec3, b: DVec3| a.length() * b.length() > 1e-24 && a.dot(b) < 0.0;
        let own_before = crate::sculpt_session::triangle_cross(*before);
        let own_after = crate::sculpt_session::triangle_cross(*after);
        (0..3).any(|corner| {
            let a = corners[corner];
            let b = corners[(corner + 1) % 3];
            self.topology
                .edge_triangles(a, b)
                .iter()
                .copied()
                .any(|other| {
                    if other == face {
                        return false;
                    }
                    let Some(corners) = self.topology.triangle(other) else {
                        return false;
                    };
                    let then = corners.map(|group| self.group_v(group));
                    let now = corners.map(|group| {
                        field
                            .slot(group)
                            .map_or_else(|| self.group_v(group), |slot| field.targets[slot])
                    });
                    folded(own_after, crate::sculpt_session::triangle_cross(now))
                        && !folded(own_before, crate::sculpt_session::triangle_cross(then))
                })
        })
    }

    fn reference_face_cross(&self, face: u32) -> Option<DVec3> {
        let corners = self.topology.triangle(face)?;
        let points = corners.map(|group| self.reference_group_v(group));
        Some(crate::sculpt_session::triangle_cross(points))
    }

    fn carry_blocked_field(&self, blocked: &BTreeSet<u32>, blend: f64, field: &mut SmoothField) {
        let mut patch_of: FxHashMap<u32, usize> = FxHashMap::default();
        let mut means: Vec<DVec3> = Vec::new();
        for &start in blocked {
            if patch_of.contains_key(&start) {
                continue;
            }
            let patch = means.len();
            let mut sum = DVec3::ZERO;
            let mut count = 0usize;
            let mut anchored = false;
            patch_of.insert(start, patch);
            let mut stack = vec![start];
            while let Some(vertex) = stack.pop() {
                match field.slot(vertex) {
                    Some(slot) => {
                        sum += field.offsets[slot];
                        count += 1;
                    }
                    None => anchored = true,
                }
                for &neighbor in self.topology.neighbors(vertex) {
                    if blocked.contains(&neighbor) && !patch_of.contains_key(&neighbor) {
                        patch_of.insert(neighbor, patch);
                        stack.push(neighbor);
                    }
                }
            }
            means.push(if anchored || count == 0 {
                DVec3::ZERO
            } else {
                sum / count as f64
            });
        }
        let reached = self.reach_from_blocked(blocked, blend, field);
        for (slot, distance, source) in reached {
            let mean = means[patch_of[&source]];
            field.offsets[slot] = mean + (field.offsets[slot] - mean) * feather(distance, blend);
        }
    }

    fn fade_blocked_field(
        &self,
        blocked: &BTreeSet<u32>,
        blend: f64,
        pin: bool,
        field: &mut SmoothField,
    ) {
        let reached = self.reach_from_blocked(blocked, blend, field);
        for (slot, distance, _) in reached {
            let keep = feather(distance, blend);
            let scale = if pin { keep } else { 0.5 + 0.5 * keep };
            field.offsets[slot] *= scale;
        }
    }

    fn reach_from_blocked(
        &self,
        blocked: &BTreeSet<u32>,
        blend: f64,
        field: &SmoothField,
    ) -> Vec<(usize, f64, u32)> {
        let mut best: FxHashMap<u32, (f64, u32)> = FxHashMap::default();
        let mut queue: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
        for &vertex in blocked {
            best.insert(vertex, (0.0, vertex));
            queue.push(Reverse((0.0_f64.to_bits(), vertex)));
        }
        let mut reached = Vec::new();
        while let Some(Reverse((bits, vertex))) = queue.pop() {
            let here = f64::from_bits(bits);
            let Some(&(nearest, source)) = best.get(&vertex) else {
                continue;
            };
            if here > nearest {
                continue;
            }
            if let Some(slot) = field.slot(vertex) {
                reached.push((slot, here, source));
            }
            for &neighbor in self.topology.neighbors(vertex) {
                if field.slot(neighbor).is_none() {
                    continue;
                }
                let next = here + (self.group_v(vertex) - self.group_v(neighbor)).length();
                if !(next < blend) || best.get(&neighbor).is_some_and(|&(known, _)| next >= known) {
                    continue;
                }
                best.insert(neighbor, (next, source));
                queue.push(Reverse((next.to_bits(), neighbor)));
            }
        }
        reached
    }
}

fn feather(distance: f64, blend: f64) -> f64 {
    let t = (distance / blend).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn preserves_orientation(reference: DVec3, before: DVec3, after: DVec3) -> bool {
    let alignment = reference.dot(after);
    if alignment >= 0.0 {
        return true;
    }
    let previous = reference.dot(before);
    previous < 0.0 && alignment * before.length() >= previous * after.length()
}
