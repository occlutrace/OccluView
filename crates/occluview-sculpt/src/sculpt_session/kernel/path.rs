use super::*;
use crate::RemeshPolicy;

/// Upper bound on the dab doses one swept step may stand for.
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

    /// Distance in millimeters of `position` from the swept path, or from `center` for a press or hold.
    pub(super) fn support_distance(&self, position: DVec3, center: DVec3) -> f64 {
        if self.path_is_active() {
            self.path_distance(position)
        } else {
            (position - center).length()
        }
    }

    /// Per-step policy: the per-dab operation, candidate and journal budgets scale with
    /// the number of dabs the swept step stands for.
    pub(super) fn step_remesh_policy(&self) -> RemeshPolicy {
        let mut policy = RemeshPolicy::standard();
        let dabs = self.step_dabs();
        policy.max_operations_per_dab *= dabs;
        policy.max_candidates_per_dab *= dabs;
        policy.max_journal_bytes_per_dab *= dabs;
        policy
    }

    /// Dab doses the swept path stands for: path length over dab spacing, capped.
    pub(super) fn step_dabs(&self) -> usize {
        if !self.path_is_active() || !(self.dab_path_spacing > 0.0) {
            return 1;
        }
        (self.path_length() / self.dab_path_spacing)
            .ceil()
            .clamp(1.0, MAX_STEP_DABS) as usize
    }

    /// Swept path length in millimeters; zero when the path has fewer than two points.
    pub(in crate::sculpt_session) fn path_length(&self) -> f64 {
        self.dab_path
            .windows(2)
            .map(|pair| (pair[1].point - pair[0].point).length())
            .sum()
    }

    /// Distance in millimeters from `point` to the swept path; `INFINITY` when the path has fewer than two points.
    pub(super) fn path_distance(&self, point: DVec3) -> f64 {
        self.dab_path
            .windows(2)
            .map(|pair| point_segment_distance(point, pair[0].point, pair[1].point))
            .fold(f64::INFINITY, f64::min)
    }

    /// Length-weighted mean stamp weight at `point` over the swept path; zero when the
    /// path has no length.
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

    /// Candidate groups within `radius` plus half the longest segment; the caller filters.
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
