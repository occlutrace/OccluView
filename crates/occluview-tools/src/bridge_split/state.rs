//! Bridge Split session state, pose, target identity and kerf limits.

use glam::{Affine3A, Vec3};
use occluview_core::{SceneMesh, SceneMeshId};
use occluview_mesh_edit::{
    BridgeSplitError, BridgeSplitRequest, CoreBridgeSplitError, CoreBridgeSplitResult,
};

use super::job::BridgeSplitJobOutput;

/// Default Bridge Split kerf in millimeters.
pub(super) const DEFAULT_BRIDGE_SPLIT_KERF_MM: f32 = 0.05;

/// Minimum Bridge Split kerf in millimeters.
pub const MIN_BRIDGE_SPLIT_KERF_MM: f32 = 0.01;

/// Maximum Bridge Split kerf in millimeters.
pub const MAX_BRIDGE_SPLIT_KERF_MM: f32 = 1.0;

/// Maximum separator-disc radius accepted by the cut manipulator, in millimeters.
const MAX_BRIDGE_SPLIT_DISC_RADIUS_MM: f32 = crate::cut::cut_manipulator::MAX_DISC_RADIUS_MM;

/// Number of 32-bit words encoding a bridge-split pose.
const POSE_WORD_COUNT: usize = 7;

/// Number of 32-bit words encoding an affine transform.
const AFFINE_WORD_COUNT: usize = 12;

/// Number of vector components in each affine column.
const AFFINE_COLUMN_COMPONENTS: usize = 3;

/// Clamp `value` to the kerf range; non-finite values become the default.
pub(super) fn clamp_bridge_split_kerf_mm(value: f32) -> f32 {
    if !value.is_finite() {
        return DEFAULT_BRIDGE_SPLIT_KERF_MM;
    }
    value.clamp(MIN_BRIDGE_SPLIT_KERF_MM, MAX_BRIDGE_SPLIT_KERF_MM)
}

/// Separator-disc placement in world space; unit normal, radius in millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeSplitPose {
    /// Disc center in world space.
    pub center: Vec3,
    /// Unit normal of the disc plane.
    pub normal: Vec3,
    /// Disc radius in millimeters.
    pub radius_mm: f32,
}

impl BridgeSplitPose {
    fn to_request(self, kerf_mm: f32) -> BridgeSplitRequest {
        BridgeSplitRequest {
            center: self.center,
            normal: self.normal,
            kerf_mm,
            disc_radius_mm: self.radius_mm,
            max_disc_radius_mm: MAX_BRIDGE_SPLIT_DISC_RADIUS_MM,
        }
    }
}

/// Snapshot of a layer; changes to id, topology, geometry, or transform stop the match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BridgeSplitTarget {
    /// Id of the target layer.
    pub layer_id: SceneMeshId,
    pub(super) topology_id: u64,
    pub(super) geometry_id: u64,
    pub(super) transform: [u32; AFFINE_WORD_COUNT],
}

impl BridgeSplitTarget {
    /// Capture the layer id, topology, geometry and transform of `entry`.
    pub fn capture(entry: &SceneMesh) -> Self {
        Self {
            layer_id: entry.id(),
            topology_id: entry.mesh.topology_id(),
            geometry_id: entry.mesh.geometry_id(),
            transform: affine_bits(&entry.transform),
        }
    }
}

/// Snapshot of a session's generation and target used to fence late results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BridgeSplitGuard {
    pub(super) session_id: u64,
    pub(super) generation: u64,
    /// Target layer and geometry snapshot this guard fences.
    pub target: BridgeSplitTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BridgeSplitWarmGuard {
    pub(super) session_id: u64,
    pub(super) target: BridgeSplitTarget,
}

/// Why a Bridge Split job or session operation failed.
#[derive(Clone, Debug, PartialEq)]
pub enum BridgeSplitToolError {
    /// The job body panicked, a worker lock was poisoned, or the target's warm-up failed.
    WorkerStopped,
    /// The pose transform could not be built.
    InvalidTransform {
        /// Message describing why the transform was rejected.
        reason: String,
    },
    /// Mesh or pose conversion failed.
    Conversion {
        /// Message describing the failed conversion.
        reason: String,
    },
    /// The split kernel rejected the request.
    Kernel(BridgeSplitError),
    /// Mesh construction or validation failed; `reason` holds the message.
    Core {
        /// Message describing the mesh construction or validation failure.
        reason: String,
    },
    /// The robust CSG backend failed.
    RobustCsg {
        /// Message describing the CSG failure.
        reason: String,
    },
}

impl From<CoreBridgeSplitError> for BridgeSplitToolError {
    fn from(value: CoreBridgeSplitError) -> Self {
        match value {
            CoreBridgeSplitError::InvalidTransform { reason } => Self::InvalidTransform { reason },
            CoreBridgeSplitError::Conversion { reason } => Self::Conversion { reason },
            CoreBridgeSplitError::Kernel(error) => Self::Kernel(error),
            CoreBridgeSplitError::Core(error) => Self::Core {
                reason: error.to_string(),
            },
            CoreBridgeSplitError::RobustCsg { reason } => Self::RobustCsg { reason },
        }
    }
}

/// Lifecycle state of a Bridge Split session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BridgeSplitMode {
    #[default]
    /// No session is active.
    Off,
    /// Placing the disc before it is planted.
    Following,
    /// A disc is planted and a job is in flight.
    PlantedPending,
    /// A preview result is ready to apply.
    PlantedReady,
    /// The last preview or warm-up failed; a warm-up failure lasts until `start` or `cancel`.
    Failed,
}

/// Latest preview result and the target guard that produced it.
#[derive(Clone, Debug)]
pub struct BridgeSplitPreview {
    /// Target guard that identifies the preview's request.
    pub guard: BridgeSplitGuard,
    /// Verified split result ready to apply.
    pub result: CoreBridgeSplitResult,
}

/// Interactive Bridge Split session state: mode, target, pose, preview and generation.
#[derive(Clone, Debug)]
pub struct BridgeSplitSession {
    mode: BridgeSplitMode,
    target: Option<BridgeSplitTarget>,
    pose: Option<BridgeSplitPose>,
    kerf_mm: f32,
    session_id: u64,
    generation: u64,
    preview: Option<BridgeSplitPreview>,
    failure: Option<BridgeSplitToolError>,
    /// Warm-BVH failure latched; cleared by `start` or `cancel`.
    warm_failure: bool,
}

impl Default for BridgeSplitSession {
    fn default() -> Self {
        Self {
            mode: BridgeSplitMode::Off,
            target: None,
            pose: None,
            kerf_mm: DEFAULT_BRIDGE_SPLIT_KERF_MM,
            session_id: 0,
            generation: 0,
            preview: None,
            failure: None,
            warm_failure: false,
        }
    }
}

impl BridgeSplitSession {
    /// Current tool phase: off, following, pending, ready or failed.
    pub fn mode(&self) -> BridgeSplitMode {
        self.mode
    }

    /// Layer the active session targets, if any.
    pub fn target(&self) -> Option<BridgeSplitTarget> {
        self.target
    }

    #[cfg(test)]
    pub(super) fn pose(&self) -> Option<BridgeSplitPose> {
        self.pose
    }

    /// Current kerf width in millimeters, clamped to the supported range.
    pub fn kerf_mm(&self) -> f32 {
        self.kerf_mm
    }

    #[cfg(test)]
    pub(super) fn generation(&self) -> u64 {
        self.generation
    }

    /// Latest preview result, when a planted session has completed.
    pub fn preview(&self) -> Option<&BridgeSplitPreview> {
        self.preview.as_ref()
    }

    /// Last preview or warm-up failure, if the session is failed.
    pub fn failure(&self) -> Option<&BridgeSplitToolError> {
        self.failure.as_ref()
    }

    /// Whether a preview is ready to apply to the scene.
    pub fn can_apply(&self) -> bool {
        matches!(self.mode, BridgeSplitMode::PlantedReady) && self.preview.is_some()
    }

    fn planted_or_failed(&self) -> bool {
        matches!(
            self.mode,
            BridgeSplitMode::PlantedPending
                | BridgeSplitMode::PlantedReady
                | BridgeSplitMode::Failed
        )
    }

    /// Starts a session on `target` with a fresh id and generation 0.
    pub(super) fn start(&mut self, target: BridgeSplitTarget) {
        self.session_id = next_nonzero_session_id(self.session_id);
        self.mode = BridgeSplitMode::Following;
        self.target = Some(target);
        self.pose = None;
        self.kerf_mm = DEFAULT_BRIDGE_SPLIT_KERF_MM;
        self.generation = 0;
        self.preview = None;
        self.failure = None;
        self.warm_failure = false;
    }

    /// Sets the following disc pose; `true` when the pose changed.
    pub fn set_follow_pose(&mut self, pose: Option<BridgeSplitPose>) -> bool {
        if self.mode != BridgeSplitMode::Following {
            return false;
        }
        if self.pose == pose {
            return false;
        }
        self.pose = pose;
        true
    }

    /// Plants the disc at `pose` and returns the guard when a new request starts.
    pub fn plant(&mut self, pose: BridgeSplitPose) -> Option<BridgeSplitGuard> {
        if self.mode != BridgeSplitMode::Following {
            return None;
        }
        self.pose = Some(pose);
        self.bump_generation_pending()
    }

    /// Move a planted or failed disc; `None` when unchanged or while following, off, or
    /// warm-failed.
    pub fn update_pose(&mut self, pose: BridgeSplitPose) -> Option<BridgeSplitGuard> {
        if self.warm_failure {
            return None;
        }
        if !self.planted_or_failed() {
            return None;
        }
        if same_pose_bits(self.pose, Some(pose)) {
            return None;
        }
        self.pose = Some(pose);
        self.bump_generation_pending()
    }

    /// Sets the kerf in millimeters; returns a new guard when a planted request restarts.
    pub fn set_kerf_mm(&mut self, value: f32) -> Option<BridgeSplitGuard> {
        if self.warm_failure {
            return None;
        }
        let clamped = clamp_bridge_split_kerf_mm(value);
        if self.kerf_mm.to_bits() == clamped.to_bits() {
            return None;
        }
        self.kerf_mm = clamped;
        if self.planted_or_failed() {
            return self.bump_generation_pending();
        }
        self.preview = None;
        self.failure = None;
        None
    }

    pub(super) fn current_guard(&self) -> Option<BridgeSplitGuard> {
        let target = self.target?;
        if matches!(self.mode, BridgeSplitMode::Following | BridgeSplitMode::Off) {
            return None;
        }
        Some(BridgeSplitGuard {
            session_id: self.session_id,
            generation: self.generation,
            target,
        })
    }

    pub(super) fn warm_guard(&self) -> Option<BridgeSplitWarmGuard> {
        Some(BridgeSplitWarmGuard {
            session_id: self.session_id,
            target: self.target?,
        })
    }

    pub(super) fn current_request(&self) -> Option<BridgeSplitRequest> {
        if self.mode != BridgeSplitMode::PlantedPending {
            return None;
        }
        self.pose.map(|pose| pose.to_request(self.kerf_mm))
    }

    pub(super) fn apply_job_output(
        &mut self,
        live_target: Option<BridgeSplitTarget>,
        output: BridgeSplitJobOutput,
    ) -> bool {
        if self.warm_failure
            || self.target != Some(output.guard.target)
            || live_target != Some(output.guard.target)
            || self.session_id != output.guard.session_id
            || self.generation != output.guard.generation
        {
            return false;
        }
        if !self.planted_or_failed() {
            return false;
        }
        match output.result {
            Ok(result) => {
                self.preview = Some(BridgeSplitPreview {
                    guard: output.guard,
                    result,
                });
                self.failure = None;
                self.mode = BridgeSplitMode::PlantedReady;
            }
            Err(error) => {
                self.preview = None;
                self.failure = Some(error);
                self.mode = BridgeSplitMode::Failed;
            }
        }
        true
    }

    /// Record a warm-BVH failure if session and live target match; moves to `Failed`.
    pub(super) fn apply_warm_failure(
        &mut self,
        live_target: Option<BridgeSplitTarget>,
        guard: BridgeSplitWarmGuard,
        error: BridgeSplitToolError,
    ) -> bool {
        if self.target != Some(guard.target)
            || live_target != Some(guard.target)
            || self.session_id != guard.session_id
            || self.mode == BridgeSplitMode::Off
        {
            return false;
        }
        self.preview = None;
        self.failure = Some(error);
        self.warm_failure = true;
        self.mode = BridgeSplitMode::Failed;
        true
    }

    /// End the session but keep its id, so a late result stays stale.
    pub(super) fn cancel(&mut self) {
        let session_id = self.session_id;
        *self = Self::default();
        self.session_id = session_id;
    }

    fn bump_generation_pending(&mut self) -> Option<BridgeSplitGuard> {
        let target = self.target?;
        self.generation = self.generation.saturating_add(1);
        self.preview = None;
        self.failure = None;
        self.warm_failure = false;
        self.mode = BridgeSplitMode::PlantedPending;
        Some(BridgeSplitGuard {
            session_id: self.session_id,
            generation: self.generation,
            target,
        })
    }
}

/// Increment a session id, wrapping from `u64::MAX` to 1 instead of 0.
pub(super) const fn next_nonzero_session_id(current: u64) -> u64 {
    match current.checked_add(1) {
        Some(next) => next,
        None => 1,
    }
}

fn same_pose_bits(lhs: Option<BridgeSplitPose>, rhs: Option<BridgeSplitPose>) -> bool {
    match (lhs, rhs) {
        (Some(lhs), Some(rhs)) => pose_bits(lhs) == pose_bits(rhs),
        (None, None) => true,
        _ => false,
    }
}

fn pose_bits(pose: BridgeSplitPose) -> [u32; POSE_WORD_COUNT] {
    [
        pose.center.x.to_bits(),
        pose.center.y.to_bits(),
        pose.center.z.to_bits(),
        pose.normal.x.to_bits(),
        pose.normal.y.to_bits(),
        pose.normal.z.to_bits(),
        pose.radius_mm.to_bits(),
    ]
}

fn affine_bits(transform: &Affine3A) -> [u32; AFFINE_WORD_COUNT] {
    let matrix = transform.matrix3;
    let columns = [
        matrix.x_axis.to_array(),
        matrix.y_axis.to_array(),
        matrix.z_axis.to_array(),
        transform.translation.to_array(),
    ];
    let mut bits = [0u32; AFFINE_WORD_COUNT];
    for (column, slots) in columns.iter().zip(
        bits.as_chunks_mut::<AFFINE_COLUMN_COMPONENTS>()
            .0
            .iter_mut(),
    ) {
        for (value, slot) in column.iter().zip(slots.iter_mut()) {
            *slot = value.to_bits();
        }
    }
    bits
}
