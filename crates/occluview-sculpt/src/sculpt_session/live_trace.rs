//! Per-pointer-call evidence for the operator console, packed into a fixed wire
//! record. The footprint report runs only with operator diagnostics enabled.

use glam::DVec3;

use super::*;
use crate::hash::{FxHashMap as HashMap, FxHashSet as HashSet};

/// Camera-facing cosine magnitude below which the footprint audit counts a face as edge-on.
const EDGE_ON_COS: f64 = 0.15;

/// Packed live dab evidence in wire order; the slot layout is frozen.
/// `words[1]` counts applied dabs, `words[39]` holds [`SCULPT_LIVE_KERNEL`].
#[derive(Clone, Copy, Debug)]
pub struct LiveTrace {
    /// Integer counters and flags in wire order.
    pub words: [u32; Self::WORDS],
    /// Float measurements in wire order.
    pub floats: [f32; Self::FLOATS],
}

impl LiveTrace {
    /// Number of integer slots.
    pub const WORDS: usize = 51;

    /// Number of float slots.
    pub const FLOATS: usize = 24;
}

/// Version written to `words[39]` of each session trace; bump when brush or remesh changes.
pub const SCULPT_LIVE_KERNEL: u32 = 523;

impl Default for LiveTrace {
    fn default() -> Self {
        Self {
            words: [0; Self::WORDS],
            floats: [0.0; Self::FLOATS],
        }
    }
}

/// Accumulators for one pointer call: brush parameters, last-dab pose and counters.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct LiveKinematics {
    pub(super) mode: u32,
    pub(super) radius: f32,
    pub(super) strength: f32,
    pub(super) pre_densify_ops: u32,
    pub(super) remesh_ops: u32,
    pub(super) keep_restored: u32,
    pub(super) keep_candidates: u32,
    pub(super) weighted: u32,
    pub(super) proposals: u32,
    /// `nx/ny/nz` carry the local sheet push direction for Deposit and Erode.
    pub(super) local_normal: bool,
    pub(super) hit_sheet: bool,
    pub(super) nx: f32,
    pub(super) ny: f32,
    pub(super) nz: f32,
    pub(super) facing: f32,
    pub(super) amplitude: f32,
    pub(super) gain: f32,
    /// Sheet-share min, max and mean, as fractions of full share.
    pub(super) front_min: f32,
    pub(super) front_max: f32,
    pub(super) front_mean: f32,
    pub(super) toward_frac: f32,
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) cz: f32,
    pub(super) vx: f32,
    pub(super) vy: f32,
    pub(super) vz: f32,
    pub(super) hn_x: f32,
    pub(super) hn_y: f32,
    pub(super) hn_z: f32,
    pub(super) target_mm: f32,
    pub(super) n_spread_deg: f32,
    pub(super) flood_mm: f32,
    pub(super) peak_move_mm: f32,
}

impl SculptSession {
    /// Build the fixed wire record for one pointer call; `before` is the counter snapshot.
    #[expect(clippy::too_many_arguments)]
    #[expect(clippy::too_many_lines)]
    pub(super) fn capture_live_trace(
        &self,
        before: DabDiagnostics,
        dabs_in_call: u32,
        moved: &[u32],
        complete: bool,
        hit: bool,
        journal_added_verts: u32,
        journal_added_tris: u32,
        journal_rewired: u32,
        journal_collapsed: u32,
    ) -> LiveTrace {
        let after = diag::peek();
        let delta = |now: u32, then: u32| now.saturating_sub(then);
        let kin = self.live_kin;
        // Bits 4 and 64 stay clear; 32 and 1024 mirror the reserved zero fields
        // `pre_densify_ops`, `keep_restored` and `keep_candidates`.
        let mut flags = 0u32;
        if self.remesh_armed {
            flags |= 1;
        }
        if self.topo_budget_open {
            flags |= 2;
        }
        if complete {
            flags |= 8;
        }
        if hit {
            flags |= 16;
        }
        if kin.keep_candidates > 0 {
            flags |= 32;
        }
        // Densify and re-triangulate share a pass, so either sets both bits.
        if kin.remesh_ops > 0 {
            flags |= 128;
            flags |= 256;
        }
        if kin.local_normal {
            flags |= 512;
        }
        if kin.keep_restored > 0 {
            flags |= 1024;
        }
        if kin.hit_sheet {
            flags |= 2048;
        }
        if self.live_trace_audit {
            flags |= 4096;
        }

        let mut peak_mm = kin.peak_move_mm as f64;
        let mut unmoved = 0u32;
        for &group in &self.dab_groups {
            let index = group as usize;
            if index >= self.group_stamp.len()
                || self.snapshot_stamp[index] != self.snapshot_generation
            {
                continue;
            }
            let travel = (self.group_v(group) - self.pre_group(group)).length();
            if travel > peak_mm {
                peak_mm = travel;
            }
            if travel <= 1e-9 {
                unmoved += 1;
            }
        }

        let audit = if self.live_trace_audit {
            let mut groups: HashSet<u32> = HashSet::default();
            for point in &self.region_points {
                groups.insert(point.group);
            }
            for &vertex in moved {
                if (vertex as usize) < self.verts.len() / 3 {
                    groups.insert(self.topology.group_of(vertex));
                }
            }
            for &group in &self.dab_groups {
                groups.insert(group);
            }
            self.audit_groups(&groups)
        } else {
            FootprintAudit::default()
        };
        let (mode, radius, strength) = (kin.mode, kin.radius, kin.strength);
        // Word 45 is the stroke's journal total, not this call's delta.
        let journal_bytes = self.stroke_topo_bytes.min(u32::MAX as u64) as u32;
        let facing_code = if kin.facing < 0.0 {
            0
        } else if kin.facing > 0.0 {
            2
        } else {
            1
        };

        // Words 16 and 17 are reserved and stay zero.
        let mut words = [0u32; LiveTrace::WORDS];
        words[0] = flags;
        words[1] = dabs_in_call;
        words[2] = self.region_points.len() as u32;
        words[3] = moved.len() as u32;
        words[4] = self.topology.group_count() as u32;
        words[5] = self.live_tris;
        words[6] = self.topo_revision.0;
        words[7] = self.dab_topo_ops as u32;
        words[8] = delta(after.seed_missing, before.seed_missing);
        words[9] = delta(after.region_empty, before.region_empty);
        words[10] = delta(after.clamp_zero, before.clamp_zero);
        words[11] = delta(after.clamp_truncated, before.clamp_truncated);
        words[12] = delta(after.gain_scaled_dabs, before.gain_scaled_dabs);
        // Word 13 is absolute permille, not a delta like its neighbors.
        words[13] = after.gain_min_permille;
        words[14] = delta(after.rollback_resets, before.rollback_resets);
        words[15] = delta(after.already_unsafe_dabs, before.already_unsafe_dabs);
        words[18] = delta(after.no_move_dabs, before.no_move_dabs);
        words[19] = delta(after.region_points_total, before.region_points_total);
        words[20] = audit.degenerate;
        words[21] = audit.below_floor;
        words[22] = audit.flipped;
        words[23] = audit.boundary;
        words[24] = journal_added_verts;
        words[25] = journal_added_tris;
        words[26] = journal_rewired;
        words[27] = journal_collapsed;
        words[28] = unmoved;
        words[29] = mode;
        words[30] = self.brush_tip as u32;
        words[31] = self.dab_groups.len() as u32;
        words[32] = kin.pre_densify_ops;
        words[33] = kin.remesh_ops;
        words[34] = kin.keep_restored;
        words[35] = kin.keep_candidates;
        words[36] = kin.weighted;
        words[37] = kin.proposals;
        words[38] = self.vertex_count() as u32;
        words[39] = SCULPT_LIVE_KERNEL;
        words[40] = (kin.target_mm * 1000.0).round().max(0.0) as u32;
        words[41] = (kin.toward_frac * 1000.0).round().clamp(0.0, 1000.0) as u32;
        words[42] = self.hit_triangle.unwrap_or(u32::MAX);
        words[43] = (kin.n_spread_deg * 100.0).round().max(0.0) as u32;
        words[44] = (kin.flood_mm * 1000.0).round().max(0.0) as u32;
        words[45] = journal_bytes;
        words[46] = facing_code;
        words[47] = (kin.front_mean * 1000.0).round().clamp(0.0, 1000.0) as u32;
        words[48] = audit.camera_back;
        words[49] = audit.camera_edge;
        words[50] = audit.camera_hid;

        let mut floats = [0.0f32; LiveTrace::FLOATS];
        floats[0] = audit.max_edge_ratio as f32;
        floats[1] = audit.smallest_area as f32;
        floats[2] = peak_mm as f32;
        floats[3] = radius;
        floats[4] = strength;
        floats[5] = kin.nx;
        floats[6] = kin.ny;
        floats[7] = kin.nz;
        floats[8] = kin.facing;
        floats[9] = kin.amplitude;
        floats[10] = kin.gain;
        floats[11] = kin.cx;
        floats[12] = kin.cy;
        floats[13] = kin.cz;
        floats[14] = kin.front_min;
        floats[15] = kin.front_max;
        floats[16] = kin.vx;
        floats[17] = kin.vy;
        floats[18] = kin.vz;
        floats[19] = kin.hn_x;
        floats[20] = kin.hn_y;
        floats[21] = kin.hn_z;
        floats[22] = kin.target_mm;
        floats[23] = kin.n_spread_deg;
        LiveTrace { words, floats }
    }

    fn audit_groups(&self, groups: &HashSet<u32>) -> FootprintAudit {
        let mut out = FootprintAudit::default();
        if groups.is_empty() {
            return out;
        }
        let mut seen: HashSet<u32> = HashSet::default();
        let mut edges: HashMap<(u32, u32), Vec<(u32, u32)>> = HashMap::default();
        for &group in groups {
            if self
                .group_retired
                .get(group as usize)
                .copied()
                .unwrap_or(true)
            {
                continue;
            }
            for &tri in self.topology.incident_triangles(group) {
                if tri >= self.live_tris || !seen.insert(tri) {
                    continue;
                }
                let Some(corners) = self.topology.triangle(tri) else {
                    continue;
                };
                if corners[0] == corners[1] || corners[1] == corners[2] || corners[0] == corners[2]
                {
                    out.degenerate += 1;
                    continue;
                }
                let a = self.group_v(corners[0]);
                let b = self.group_v(corners[1]);
                let c = self.group_v(corners[2]);
                let post_cross = (b - a).cross(c - a);
                let double_area = post_cross.length();
                out.smallest_area = out.smallest_area.min(double_area);
                let (ab, bc, ca) = ((b - a).length(), (c - b).length(), (a - c).length());
                let longest = ab.max(bc).max(ca);
                let shortest = ab.min(bc).min(ca);
                if shortest > 1e-12 {
                    out.max_edge_ratio = out.max_edge_ratio.max(longest / shortest);
                }
                if double_area < guards::LIVE_PAINTABLE_AREA {
                    out.below_floor += 1;
                }
                let view = DVec3::new(
                    self.live_kin.vx as f64,
                    self.live_kin.vy as f64,
                    self.live_kin.vz as f64,
                );
                let facing = self.live_kin.facing as f64;
                if view.length() > 1e-12
                    && facing != 0.0
                    && double_area >= guards::LIVE_PAINTABLE_AREA
                {
                    let view = view.normalize_or_zero();
                    let now_signed = post_cross * facing;
                    // Front faces have signed n·view < 0; edge-on faces draw empty.
                    let post_cam = -now_signed.dot(view);
                    let now_cos = post_cam / double_area;
                    if post_cam < 0.0 {
                        out.camera_back += 1;
                    } else if now_cos.abs() < EDGE_ON_COS {
                        out.camera_edge += 1;
                    }
                    let pre_a = self.pre_group(corners[0]);
                    let pre_b = self.pre_group(corners[1]);
                    let pre_c = self.pre_group(corners[2]);
                    let pre_cross = (pre_b - pre_a).cross(pre_c - pre_a) * facing;
                    let pre_geom = pre_cross.length();
                    if pre_geom > 1e-18 {
                        let pre_cam = -pre_cross.dot(view);
                        let pre_cos = pre_cam / pre_geom;
                        let hidden_now = post_cam < 0.0 || now_cos.abs() < EDGE_ON_COS;
                        if pre_cos > EDGE_ON_COS && hidden_now {
                            out.camera_hid += 1;
                        }
                    }
                }
                for k in 0..3 {
                    let u = corners[k];
                    let v = corners[(k + 1) % 3];
                    edges.entry((u.min(v), u.max(v))).or_default().push((u, v));
                }
            }
        }
        for occ in edges.into_values() {
            if occ.len() == 1 {
                out.boundary += 1;
            } else if occ.len() == 2 && occ[0] == occ[1] {
                out.flipped += 1;
            }
        }
        out
    }
}

#[derive(Clone, Copy)]
struct FootprintAudit {
    degenerate: u32,
    below_floor: u32,
    flipped: u32,
    boundary: u32,
    camera_back: u32,
    camera_edge: u32,
    camera_hid: u32,
    max_edge_ratio: f64,
    smallest_area: f64,
}

/// Counters start at zero; `smallest_area` starts at infinity.
impl Default for FootprintAudit {
    fn default() -> Self {
        Self {
            degenerate: 0,
            below_floor: 0,
            flipped: 0,
            boundary: 0,
            camera_back: 0,
            camera_edge: 0,
            camera_hid: 0,
            max_edge_ratio: 0.0,
            smallest_area: f64::INFINITY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_trace_stamps_kernel_version_and_dab_count() {
        let mut session = SculptSession::new(
            vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            vec![0, 1, 2],
        )
        .expect("valid mesh fixture");
        session.start_stroke();
        session.remesh_armed = false;
        session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
        let result = session.dab_at_ray_visible(
            DVec3::new(0.2, 0.2, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
            SculptRayConstraints::default(),
        );
        assert_eq!(result.live.words[1], 1);
        assert_eq!(result.live.words[39], SCULPT_LIVE_KERNEL);
    }
}
