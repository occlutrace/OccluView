use glam::{Affine3A, Vec3};
use occluview_core::{SceneMesh, SceneMeshId};
use occluview_mesh_edit::{BridgeSplitError, BridgeSplitRequest, CoreBridgeSplitError};

use super::job::BridgeSplitJobOutput;

/// Default kerf width, in millimeters.
pub(super) const DEFAULT_BRIDGE_SPLIT_KERF_MM: f32 = 0.05;

/// Smallest kerf width the session accepts, in millimeters.
pub(crate) const MIN_BRIDGE_SPLIT_KERF_MM: f32 = 0.01;

/// Largest kerf width the session accepts, in millimeters.
pub(crate) const MAX_BRIDGE_SPLIT_KERF_MM: f32 = 1.0;

/// Shares Cut's disc radius bound.
const MAX_BRIDGE_SPLIT_DISC_RADIUS_MM: f32 = crate::cut::cut_manipulator::MAX_DISC_RADIUS_MM;

/// Clamps a requested kerf, in millimeters, to the inclusive range
/// `MIN_BRIDGE_SPLIT_KERF_MM..=MAX_BRIDGE_SPLIT_KERF_MM`; a non-finite value
/// becomes the default.
pub(super) fn clamp_bridge_split_kerf_mm(value: f32) -> f32 {
    if !value.is_finite() {
        return DEFAULT_BRIDGE_SPLIT_KERF_MM;
    }
    value.clamp(MIN_BRIDGE_SPLIT_KERF_MM, MAX_BRIDGE_SPLIT_KERF_MM)
}

/// Separator-disc placement in world space; unit normal, radius in millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BridgeSplitPose {
    pub(crate) center: Vec3,
    pub(crate) normal: Vec3,
    pub(crate) radius_mm: f32,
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

/// Snapshot of a layer at session start; any change to id, topology, geometry,
/// or transform stops the match, and the transform is compared by bit pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BridgeSplitTarget {
    pub(crate) layer_id: SceneMeshId,
    pub(crate) topology_id: u64,
    pub(crate) geometry_id: u64,
    pub(crate) transform: [u32; 12],
}

impl BridgeSplitTarget {
    pub(crate) fn capture(entry: &SceneMesh) -> Self {
        Self {
            layer_id: entry.id(),
            topology_id: entry.mesh.topology_id(),
            geometry_id: entry.mesh.geometry_id(),
            transform: affine_bits(&entry.transform),
        }
    }
}

/// Identity of one preview request: session, generation, and target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BridgeSplitGuard {
    pub(crate) session_id: u64,
    pub(crate) generation: u64,
    pub(crate) target: BridgeSplitTarget,
}

/// Identity of one warm-up request: session and target only, no generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BridgeSplitWarmGuard {
    pub(crate) session_id: u64,
    pub(crate) target: BridgeSplitTarget,
}

/// Why a preview or warm-up produced no result.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BridgeSplitToolError {
    /// The worker stopped, the job was cancelled, the job body panicked, a worker
    /// lock was poisoned, or the target's warm-up failed.
    WorkerStopped,
    /// The layer transform cannot be used for editing.
    InvalidTransform { reason: String },
    /// A transformed value cannot be represented in the kernel precision.
    Conversion { reason: String },
    /// The split kernel rejected the input or its output.
    Kernel(BridgeSplitError),
    /// Mesh construction or validation failed; `reason` holds the message.
    Core { reason: String },
    /// The robust CSG fallback failed.
    RobustCsg { reason: String },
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

/// Lifecycle of one Bridge Split session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BridgeSplitMode {
    /// No session; the disc, preview and failure are cleared.
    #[default]
    Off,
    /// The disc follows the pointer; nothing has been planted.
    Following,
    /// The disc is placed and a preview for the current generation is in flight.
    PlantedPending,
    /// The newest preview is ready to apply.
    PlantedReady,
    /// The last preview or warm-up failed; a warm-up failure lasts until `start` or `cancel`.
    Failed,
}

/// A preview result and the identity of the request that produced it.
#[derive(Clone, Debug)]
pub(crate) struct BridgeSplitPreview {
    pub(crate) guard: BridgeSplitGuard,
    pub(crate) result: occluview_mesh_edit::CoreBridgeSplitResult,
}

/// One Bridge Split session: mode, planted pose, kerf, preview, and failure.
#[derive(Clone, Debug)]
pub(crate) struct BridgeSplitSession {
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
    pub(crate) fn mode(&self) -> BridgeSplitMode {
        self.mode
    }

    pub(crate) fn target(&self) -> Option<BridgeSplitTarget> {
        self.target
    }

    #[cfg(test)]
    pub(super) fn pose(&self) -> Option<BridgeSplitPose> {
        self.pose
    }

    pub(crate) fn kerf_mm(&self) -> f32 {
        self.kerf_mm
    }

    #[cfg(test)]
    pub(super) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn preview(&self) -> Option<&BridgeSplitPreview> {
        self.preview.as_ref()
    }

    pub(crate) fn failure(&self) -> Option<&BridgeSplitToolError> {
        self.failure.as_ref()
    }

    /// True when a preview for the planted disc is available to apply.
    pub(crate) fn can_apply(&self) -> bool {
        matches!(self.mode, BridgeSplitMode::PlantedReady) && self.preview.is_some()
    }

    /// True in the modes that accept a preview result or a new generation.
    fn planted_or_failed(&self) -> bool {
        matches!(
            self.mode,
            BridgeSplitMode::PlantedPending
                | BridgeSplitMode::PlantedReady
                | BridgeSplitMode::Failed
        )
    }

    /// Starts a session on `target` with a fresh id and generation 0.
    pub(crate) fn start(&mut self, target: BridgeSplitTarget) {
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

    pub(crate) fn set_follow_pose(&mut self, pose: Option<BridgeSplitPose>) -> bool {
        if self.mode != BridgeSplitMode::Following {
            return false;
        }
        if self.pose == pose {
            return false;
        }
        self.pose = pose;
        true
    }

    pub(crate) fn plant(&mut self, pose: BridgeSplitPose) -> Option<BridgeSplitGuard> {
        if self.mode != BridgeSplitMode::Following {
            return None;
        }
        self.pose = Some(pose);
        self.bump_generation_pending()
    }

    /// Moves a planted or failed disc and returns the guard for the new preview.
    /// `None` when the pose is unchanged at bit level, the session is following
    /// or off, or a warm-up failure is latched.
    pub(crate) fn update_pose(&mut self, pose: BridgeSplitPose) -> Option<BridgeSplitGuard> {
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

    pub(crate) fn set_kerf_mm(&mut self, value: f32) -> Option<BridgeSplitGuard> {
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

    /// Guard for a planted or failed session; `None` while following or off.
    pub(crate) fn current_guard(&self) -> Option<BridgeSplitGuard> {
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

    pub(crate) fn warm_guard(&self) -> Option<BridgeSplitWarmGuard> {
        Some(BridgeSplitWarmGuard {
            session_id: self.session_id,
            target: self.target?,
        })
    }

    pub(crate) fn current_request(&self) -> Option<BridgeSplitRequest> {
        if self.mode != BridgeSplitMode::PlantedPending {
            return None;
        }
        self.pose.map(|pose| pose.to_request(self.kerf_mm))
    }

    pub(crate) fn apply_job_output(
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

    /// Records a warm-BVH failure if session and live target match; moves to
    /// `Failed` until `start` or `cancel`.
    pub(crate) fn apply_warm_failure(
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
    pub(crate) fn cancel(&mut self) {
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

fn pose_bits(pose: BridgeSplitPose) -> [u32; 7] {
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

/// Column-major matrix axes followed by the translation, as `f32` bits.
fn affine_bits(transform: &Affine3A) -> [u32; 12] {
    let matrix = transform.matrix3;
    let columns = [
        matrix.x_axis.to_array(),
        matrix.y_axis.to_array(),
        matrix.z_axis.to_array(),
        transform.translation.to_array(),
    ];
    let mut bits = [0u32; 12];
    for (column, slots) in columns.iter().zip(bits.as_chunks_mut::<3>().0.iter_mut()) {
        for (value, slot) in column.iter().zip(slots.iter_mut()) {
            *slot = value.to_bits();
        }
    }
    bits
}
