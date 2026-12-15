//! Mutable sculpt session over one welded triangle mesh.
//!
//! Owns live positions in millimeters (`f32` storage), normals, stroke undo and the
//! topology journal. Brush counters are thread-local and shared by every session on
//! the thread.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use glam::DVec3;

use grid::GroupGrid;
use live_trace::LiveKinematics;
use ray_buckets::TriBuckets;
use sheet::SpineSample;
use wall::WallProbe;

pub use crate::TipStamp;
pub use crate::{RemeshPolicy, SurfacePoint, SurfaceTopology, TopologyRevision};
pub use history::StrokeRecord;
pub use kernel::{TopoJournal, TopoSlice};
pub use live_trace::{LiveTrace, SCULPT_LIVE_KERNEL};
pub use stroke::tip_dab_spacing_mm;
pub use visible_ray::SculptRayConstraints;

/// Brush time one full dab dose stands for, in milliseconds.
pub const DWELL_FULL_DOSE_MS: f64 = 120.0;

/// Same dose expressed in seconds.
pub const DWELL_FULL_DOSE_SECONDS: f64 = DWELL_FULL_DOSE_MS / 1000.0;

/// Smallest item count that takes a rayon-parallel path with the `parallel` feature.
#[cfg(feature = "parallel")]
pub(crate) const PAR_FLOOR: usize = 8192;

mod diag {
    use std::cell::Cell;

    use super::DabDiagnostics;

    thread_local! {
        static DAB: Cell<DabDiagnostics> = const { Cell::new(DabDiagnostics::new()) };
    }

    pub(super) fn reset() {
        DAB.with(|slot| slot.set(DabDiagnostics::new()));
    }

    pub(super) fn bump(edit: impl FnOnce(&mut DabDiagnostics)) {
        DAB.with(|slot| {
            let mut current = slot.get();
            edit(&mut current);
            slot.set(current);
        });
    }

    pub(super) fn take() -> DabDiagnostics {
        DAB.with(|slot| {
            let current = slot.get();
            slot.set(DabDiagnostics::new());
            current
        })
    }

    pub(super) fn peek() -> DabDiagnostics {
        DAB.with(Cell::get)
    }
}

mod grid;
mod guards;
mod history;
mod kernel;
mod live_trace;
mod material;
mod ray_buckets;
mod session;
mod sheet;
mod stroke;
mod visible_ray;
mod wall;

/// Per-stroke dab counters; slots 4, 5 and 7 are reserved for wire compatibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DabDiagnostics {
    /// Dabs rejected because no seed triangle was hit.
    pub seed_missing: u32,
    /// Dabs rejected because the flood region held no points.
    pub region_empty: u32,
    /// Steps held in place by a missing or non-positive budget.
    pub clamp_zero: u32,
    /// Steps shortened to the altitude budget.
    pub clamp_truncated: u32,
    /// RESERVED. Always zero; kept so the wire order does not shift.
    pub gain_scaled_dabs: u32,
    /// RESERVED. `new` and `Default` set 1000.
    pub gain_min_permille: u32,
    /// Steps that triggered rollback of unsafe corners.
    pub rollback_resets: u32,
    /// RESERVED. Never written; always zero.
    pub already_unsafe_dabs: u32,
    /// Dabs that left every vertex in place.
    pub no_move_dabs: u32,
    /// Region points summed over all dabs.
    pub region_points_total: u32,
}

impl DabDiagnostics {
    /// Counters with every field zero except `gain_min_permille`, which starts at 1000.
    pub const fn new() -> Self {
        Self {
            seed_missing: 0,
            region_empty: 0,
            clamp_zero: 0,
            clamp_truncated: 0,
            gain_scaled_dabs: 0,
            gain_min_permille: 1000,
            rollback_resets: 0,
            already_unsafe_dabs: 0,
            no_move_dabs: 0,
            region_points_total: 0,
        }
    }

    /// Pack the counters in wire order.
    pub fn encode(self) -> [u32; 10] {
        [
            self.seed_missing,
            self.region_empty,
            self.clamp_zero,
            self.clamp_truncated,
            self.gain_scaled_dabs,
            self.gain_min_permille,
            self.rollback_resets,
            self.already_unsafe_dabs,
            self.no_move_dabs,
            self.region_points_total,
        ]
    }
}

impl Default for DabDiagnostics {
    fn default() -> Self {
        Self::new()
    }
}

/// Brush modes. The discriminants are part of the wire contract.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrushMode {
    /// Raise the surface along the sheet axis.
    Deposit = 0,
    /// Lower the surface along the sheet axis.
    Erode = 1,
    /// Fair the region toward a smoother surface.
    Smooth = 2,
    /// Level the footprint toward its centroid plane along the sheet axis.
    Flatten = 3,
    /// Gently even small surface detail while preserving the broad form.
    Relax = 4,
}

impl BrushMode {
    /// Map a wire discriminant back to its mode; unknown values give `None`.
    pub fn from_u32(v: u32) -> Option<BrushMode> {
        match v {
            0 => Some(BrushMode::Deposit),
            1 => Some(BrushMode::Erode),
            2 => Some(BrushMode::Smooth),
            3 => Some(BrushMode::Flatten),
            4 => Some(BrushMode::Relax),
            _ => None,
        }
    }
}

/// One brush dab and the parameters that shape it.
#[derive(Clone, Copy)]
pub struct Dab {
    /// Brush center in mesh-local millimeters.
    pub center: DVec3,
    /// Falloff radius in mesh-local millimeters.
    pub radius: f64,
    /// Requested intensity from 0 to 1; each brush clamps it.
    pub strength: f64,
    /// View direction in mesh-local space; sets the seed ray and facing.
    pub view: DVec3,
    /// Deformation to apply.
    pub mode: BrushMode,
}

#[derive(Clone, Copy)]
struct StrokePathState {
    origin: DVec3,
    dir: DVec3,
    view_axis: DVec3,
    hit: DVec3,
    normal: DVec3,
    triangle: u32,
    near: f64,
    far: f64,
}

#[derive(Clone, Copy)]
struct PathSample {
    point: DVec3,
    triangle: u32,
}

#[derive(Clone, Copy)]
struct RegionQueueEntry {
    group: u32,
    distance: f64,
}

impl PartialEq for RegionQueueEntry {
    fn eq(&self, other: &Self) -> bool {
        self.group == other.group && self.distance.to_bits() == other.distance.to_bits()
    }
}

impl Eq for RegionQueueEntry {}

impl PartialOrd for RegionQueueEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// Min-heap on `distance`; equal distances pop the lower group id first.
impl Ord for RegionQueueEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .distance
            .total_cmp(&self.distance)
            .then_with(|| other.group.cmp(&self.group))
    }
}

/// Outcome of one pointer step along a stroke.
pub struct StrokePathResult {
    /// Endpoint position and surface normal in mesh-local millimeters; `None` on
    /// a miss, a missing hit face or a break.
    pub hit: Option<(DVec3, DVec3)>,
    /// Vertices whose position or normal may have changed, sorted and deduplicated.
    pub moved: Vec<u32>,
    /// `true` for every result from the step entry points; a canceled call returns `None` instead.
    pub complete: bool,
    /// Topology edits committed during this step.
    pub topo: TopoSlice,
    /// Counters and measurements for this step.
    pub live: LiveTrace,
}

fn triangle_cross(points: [DVec3; 3]) -> DVec3 {
    (points[1] - points[0]).cross(points[2] - points[0])
}

fn triangle_quality(points: [DVec3; 3], double_area: f64) -> f64 {
    let squared_edges = [(0, 1), (1, 2), (2, 0)]
        .into_iter()
        .map(|(a, b)| {
            let edge = points[b] - points[a];
            edge.dot(edge)
        })
        .sum::<f64>();
    if squared_edges <= 1e-18 {
        0.0
    } else {
        2.0 * 3.0f64.sqrt() * double_area / squared_edges
    }
}

fn stored_position(position: DVec3) -> DVec3 {
    DVec3::new(
        position.x as f32 as f64,
        position.y as f32 as f64,
        position.z as f32 as f64,
    )
}

/// Kernel state for sculpting one welded mesh, including undo and topology.
pub struct SculptSession {
    /// Live vertex positions, interleaved xyz in millimeters; direct writes bypass undo and grid.
    pub verts: Vec<f32>,
    /// Material coordinate each vertex stands for; safety is measured from it.
    reference_verts: Vec<f32>,
    opening_verts: Vec<f32>,
    opening_tris: Vec<u32>,
    wall_probe: Option<WallProbe>,
    reference_wall_mm: Vec<f32>,
    reference_wall_at: Vec<[f32; 3]>,
    wall_facing: Option<f64>,
    material_mark: Vec<u32>,
    input_spacing_mm: f64,
    reference_normals: Vec<f32>,
    tris: Vec<u32>,
    topology: SurfaceTopology,
    rays: TriBuckets,
    ray_test_marks: Vec<u32>,
    ray_test_epoch: u32,
    hit_triangle: Option<u32>,
    brush_normals: Vec<f32>,
    display_normals: Vec<f32>,
    normal_member_output: Vec<glam::Vec3>,
    normal_triangles: Vec<u32>,
    normal_face_slots: Vec<u32>,
    normal_group_faces: Vec<DVec3>,
    normal_display_faces: Vec<glam::Vec3>,
    brush_grid: GroupGrid,
    brush_grid_radius: f64,
    group_stamp: Vec<u32>,
    stamp_generation: u32,
    selection_stamp: Vec<u32>,
    selection_generation: u32,
    snapshot_stamp: Vec<u32>,
    dab_groups: Vec<u32>,
    pre_pos: Vec<[f32; 3]>,
    snapshot_generation: u32,
    step_budget: Vec<f32>,
    smooth_stroke_travel: Vec<f32>,
    stroke_open: bool,
    stroke_mark: Vec<u32>,
    stroke_epoch: u32,
    stroke_indices: Vec<u32>,
    stroke_positions: Vec<f32>,
    stroke_path: Option<StrokePathState>,
    spine: Vec<SpineSample>,
    sheet_axis: Vec<[f32; 3]>,
    sheet_axis_mark: Vec<u32>,
    sheet_axis_epoch: u32,
    stroke_normal: Vec<[f32; 3]>,
    stroke_normal_mark: Vec<u32>,
    sheet_votes: Vec<(DVec3, DVec3, f64)>,
    /// The path the current step sweeps; empty for a press or a hold.
    dab_path: Vec<PathSample>,
    dab_path_spacing: f64,
    path_scratch: Vec<u32>,
    stroke_clip_planes: Vec<[f64; 4]>,
    dirty_marks: Vec<u32>,
    dirty_epoch: u32,
    dirty_touched: Vec<u32>,
    tri_marks: Vec<u32>,
    tri_epoch: u32,
    region_points: Vec<SurfacePoint>,
    region_candidates: Vec<u32>,
    region_heap: BinaryHeap<RegionQueueEntry>,
    region_distance: Vec<f64>,
    region_normal: Vec<[f32; 3]>,
    rollback_marks: Vec<u32>,
    rollback_epoch: u32,
    rollback_factor: Vec<f32>,
    weights: Vec<(u32, f64)>,
    proposals: Vec<(u32, DVec3)>,
    layer_triangles: Vec<u32>,
    layer_origins: Vec<DVec3>,
    layer_groups: Vec<u32>,
    layer_unsafe: Vec<u32>,
    layer_controls: Vec<u32>,
    layer_affected: Vec<u32>,
    #[cfg(feature = "parallel")]
    normal_scratch: Vec<(f32, Option<DVec3>)>,
    #[cfg(feature = "parallel")]
    budget_scratch: Vec<f32>,
    dab_dose: f64,
    session_base_groups: u32,
    retired_groups: u32,
    stroke_retired_base: u32,
    brush_tip: TipStamp,
    dab_axis: Option<DVec3>,
    dab_axis_memory: Option<DVec3>,
    preserve_skirt: bool,
    normal_scope: Vec<u32>,
    group_area: Vec<f32>,
    fairing_scratch: crate::FairingScratch,
    denoise_amount: Vec<f64>,
    denoise_pass: Vec<(u32, f64)>,
    /// This stroke's topology journal; it is the undo record for the whole stroke.
    topo_journal: TopoJournal,
    dab_topo_mark: (usize, usize, usize, usize),
    /// Live face count; live faces occupy a dense prefix of `tris` and `topology.triangles`.
    live_tris: u32,
    /// Accepted face slot each live raw triangle descends from; splits inherit it.
    face_origin: Vec<u32>,
    /// Path-connected sheet identity per welded group; topology ops never cross components.
    sheet_component: Vec<u32>,
    group_retired: Vec<bool>,
    topo_revision: TopologyRevision,
    stroke_topo_bytes: u64,
    topo_budget_open: bool,
    dab_topo_ops: usize,
    op_stage_base: usize,
    op_stage_limit: usize,
    remesh_armed: bool,
    live_kin: LiveKinematics,
    live_trace_audit: bool,
    topo_touched: Vec<u32>,
    dab_dirty_triangles: Vec<u32>,
    dab_added_parents: Vec<(u32, u32, u32)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_starts_the_gain_floor_at_one_thousand_permille() {
        assert_eq!(
            DabDiagnostics::new().encode(),
            [0, 0, 0, 0, 0, 1000, 0, 0, 0, 0]
        );
    }

    #[test]
    fn default_diagnostics_matches_new_gain_floor() {
        assert_eq!(
            DabDiagnostics::default().encode(),
            DabDiagnostics::new().encode()
        );
    }

    #[test]
    fn brush_mode_wire_discriminants_round_trip() {
        for mode in [
            BrushMode::Deposit,
            BrushMode::Erode,
            BrushMode::Smooth,
            BrushMode::Flatten,
            BrushMode::Relax,
        ] {
            assert_eq!(BrushMode::from_u32(mode as u32), Some(mode));
        }
        assert_eq!(BrushMode::from_u32(5), None);
    }

    #[test]
    fn brush_mode_discriminants_match_the_wire_contract() {
        assert_eq!(BrushMode::Deposit as u32, 0);
        assert_eq!(BrushMode::Erode as u32, 1);
        assert_eq!(BrushMode::Smooth as u32, 2);
        assert_eq!(BrushMode::Flatten as u32, 3);
        assert_eq!(BrushMode::Relax as u32, 4);
    }
}
