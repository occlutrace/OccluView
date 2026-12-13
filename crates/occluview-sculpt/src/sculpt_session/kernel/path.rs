//! One swept stroke step and the dose laws shared by each brush.
//!
//! A pointer call covers the path from the previous step's end to the pointer
//! (at most `step_reach`, see `stroke.rs`). The step builds one footprint along
//! that path, deforms and remeshes once, and ends with the brush under the
//! pointer instead of a backlog of dabs behind it.
//!
//! Brush dose is elapsed time, capped to one full interval by the caller; each
//! vertex takes the tip stamp averaged over the path, then receives its share.

use super::*;
use crate::RemeshPolicy;

/// Dab budgets one swept step may spend on its remesh. The travel bound keeps
/// one step within four radii; this caps the denser knife trail's remesh work
/// at sixteen dab-equivalents.
const MAX_STEP_DABS: f64 = 16.0;

fn point_segment_distance(point: DVec3, a: DVec3, b: DVec3) -> f64 {
    let segment = b - a;
    let length_squared = segment.dot(segment);
    let t = if length_squared > 1e-24 {
        ((point - a).dot(segment) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point - (a + segment * t)).length()
}

impl SculptSession {
    pub(super) fn path_is_active(&self) -> bool {
        self.dab_path.len() >= 2
    }

    /// Distance of `position` from the footprint's spine: the swept path, or
    /// the dab centre for a press or a hold.
    pub(super) fn support_distance(&self, position: DVec3, center: DVec3) -> f64 {
        if self.path_is_active() {
            self.path_distance(position)
        } else {
            (position - center).length()
        }
    }

    /// The remesh policy of the current step. A swept step stands for the
    /// dabs its path would have laid, and takes their operation, candidate
    /// and journal budgets, so one pass does the work their cycles did.
    pub(super) fn step_remesh_policy(&self) -> RemeshPolicy {
        let mut policy = RemeshPolicy::standard();
        let dabs = self.step_dabs();
        policy.max_operations_per_dab *= dabs;
        policy.max_candidates_per_dab *= dabs;
        policy.max_journal_bytes_per_dab *= dabs;
        policy
    }

    /// How many dabs the current step stands for: its path in dab spacings,
    /// at least one, at most the step's budget cap. A press or a hold is one.
    pub(super) fn step_dabs(&self) -> usize {
        if !self.path_is_active() || !(self.dab_path_spacing > 0.0) {
            return 1;
        }
        (self.path_length() / self.dab_path_spacing)
            .ceil()
            .clamp(1.0, MAX_STEP_DABS) as usize
    }

    pub(in crate::sculpt_session) fn path_length(&self) -> f64 {
        self.dab_path
            .windows(2)
            .map(|pair| (pair[1].point - pair[0].point).length())
            .sum()
    }

    /// Shortest distance from `point` to the swept path.
    pub(super) fn path_distance(&self, point: DVec3) -> f64 {
        self.dab_path
            .windows(2)
            .map(|pair| point_segment_distance(point, pair[0].point, pair[1].point))
            .fold(f64::INFINITY, f64::min)
    }

    /// The tip stamp averaged over the swept path at `point`.
    pub(super) fn path_mean_stamp(&self, point: DVec3, radius: f64) -> f64 {
        let mut stamped = 0.0;
        let mut length = 0.0;
        for pair in self.dab_path.windows(2) {
            let segment = pair[1].point - pair[0].point;
            stamped +=
                crate::segment_stamp_weight(self.brush_tip, point - pair[0].point, segment, radius);
            length += segment.length();
        }
        if length > 1e-12 {
            (stamped / length).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Candidate groups within reach of the swept path, each once. Every group
    /// within `radius` is included, plus a half-longest-segment margin; the
    /// caller applies the exact support distance.
    pub(super) fn path_candidates(&mut self, radius: f64, out: &mut Vec<u32>) {
        out.clear();
        let longest = self
            .dab_path
            .windows(2)
            .map(|pair| (pair[1].point - pair[0].point).length())
            .fold(0.0f64, f64::max);
        let reach = radius + longest * 0.5;
        let generation = self.next_stamp();
        let mut found = std::mem::take(&mut self.path_scratch);
        for index in 0..self.dab_path.len() {
            let point = self.dab_path[index].point;
            self.brush_grid.query_radius(point, reach, &mut found);
            for &group in &found {
                if self.group_stamp[group as usize] != generation {
                    self.group_stamp[group as usize] = generation;
                    out.push(group);
                }
            }
        }
        self.path_scratch = found;
    }
}
