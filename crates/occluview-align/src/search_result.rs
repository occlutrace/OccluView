//! Result types for scan-to-scan registration, in millimetres.
//!
//! A pose corrects the snapshotted moving frame; missing evidence is never zero.

use crate::{FitRejection, Rigid, Soup};
use glam::{DAffine3, DVec3};
use std::time::Duration;

/// Evidence class; accepting a pose does not change this class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Confidence {
    Verified,
    Probable,
    Ambiguous,
    #[default]
    Weak,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    Complete,
    Deadline,
    Cancelled,
    NoUsableSurface,
    ResourceLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NormalPolicy {
    #[default]
    Match,
    Opposed,
    Unsigned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingReason {
    NoSupport,
    Degenerate,
    NotEvaluated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputField {
    MovingPositions,
    FixedPositions,
    MovingAffine,
    FixedAffine,
    SeedRotation,
    SeedTranslation,
    LandmarkMoving,
    LandmarkFixed,
    LandmarkNormals,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignmentInputError {
    NonFinite {
        field: InputField,
        index: usize,
    },
}

/// An explicit measurement or an explicit absence of evidence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metric<T> {
    Measured(T),
    Missing(MissingReason),
}
impl<T> Default for Metric<T> {
    fn default() -> Self {
        Self::Missing(MissingReason::NotEvaluated)
    }
}

/// Input validation coverage; incomplete checking forbids high confidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputCheck {
    Complete,
    Partial {
        checked: usize,
        total: usize,
    },
}

/// Where a candidate's motion came from (order defines family ids).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedOrigin {
    Start,
    Landmarks,
    FeatureSame,
    FeatureOpposed,
    PrincipalFrame,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CandidateId {
    pub family: u8,
    pub proposal: u32,
}

/// How the seating of a pose ended; independent of pose confidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RefinementTermination {
    #[default]
    NotStarted,
    StepSmall,
    IterationLimit,
    NoCorrespondences,
    Singular,
    NumericalTrialRejected,
    Cancelled,
    Deadline,
}

/// Explanations retained with the pose; none authorize scene edits.
#[derive(Clone, Debug, PartialEq)]
pub enum EvidenceReason {
    InsufficientSupport,
    UnobservableMotion,
    CloseRival,
    PolicyConflict,
    SuspectedUnitsOrDeformation,
    MissingNormals,
    UnvalidatedInput,
    BudgetExhausted,
    InvalidSeed,
    LandmarkRejected(FitRejection),
    UniquenessNotEstablished,
    InvalidTopology,
}

/// Area-weighted residual statistics in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResidualSummary {
    pub median: f64,
    pub rms: f64,
    pub p95: f64,
}

/// What one pose is worth: the common region within 0.5 mm, facing as the policy asks.
#[derive(Clone, Debug, Default, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent evidence passes have separate completeness invariants"
)]
pub struct CandidateEvidence {
    pub eligible_area_mm2: Metric<[f64; 2]>,
    /// Whether each scan was read on its triangles or an even cloud, moving then fixed.
    pub original_surface_exact: [bool; 2],
    pub coverage_02: Metric<[f64; 2]>,
    pub coverage_05: Metric<[f64; 2]>,
    pub common_area_mm2: Metric<f64>,
    pub overlap_smaller: Metric<f64>,
    pub euclidean_mm: Metric<ResidualSummary>,
    pub inlier_ratio: Metric<f64>,
    pub effective_cells: Metric<u32>,
    pub orientation_fraction: Metric<f64>,
    pub reciprocal_fraction: Metric<f64>,
    pub info_eigenvalues: Metric<[f64; 6]>,
    pub info_eigenvectors: Metric<[[f64; 6]; 6]>,
    pub weak_twists: Vec<[f64; 6]>,
    pub rival_gap: Metric<f64>,
    /// RMS over probes that did not seat the pose over those that did, floored at 0.02 mm.
    pub holdout_ratio: Metric<f64>,
    /// Largest centre drift (mm) and turn (degrees) when each eighth of the surface is left out.
    pub jackknife_mm_deg: Metric<[f64; 2]>,
    /// Common area of both directions with a falloff by standoff; the ranking objective.
    pub score: Metric<f64>,
    pub size_trend: Metric<f64>,
    pub verification_complete: bool,
    pub holdout_complete: bool,
    pub jackknife_complete: bool,
    pub rival_probes_complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchProfile {
    #[default]
    Standard,
    /// The neighbourhood of the given placements only; never Verified.
    Local,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RegionPolicy {
    #[default]
    AllEligible,
    ReferenceRoi,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchSettings {
    pub normal_policy: NormalPolicy,
    pub profile: SearchProfile,
    /// Returned pose cap, effective range 1 through 5.
    pub top_k: usize,
    pub reference_regions: RegionPolicy,
    /// Wall allowance including validation.
    pub wall_limit: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FamilyEvidence {
    pub family: SeedOrigin,
    pub examined: u32,
    pub retained: u32,
}

/// Completed work; elapsed wall time is not part of the deterministic result.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SearchWork {
    pub families: Vec<FamilyEvidence>,
    pub examined_poses: u64,
    pub retained_poses: u32,
    pub iterations: u64,
    pub elapsed: Duration,
}

/// Versioned interpretation of a result, independent of scene authority.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchProvenance {
    pub settings: SearchSettings,
    pub threshold_set_id: &'static str,
    pub algorithm_version: u32,
    pub input_revisions: [u64; 2],
    pub masked: [bool; 2],
}

/// Finite proper rigid correction of the snapshotted moving input frame.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentCandidate {
    pub id: CandidateId,
    /// Correction; absolute scene affine is pose times authored affine.
    pub pose: Rigid,
    pub confidence: Confidence,
    pub evidence: CandidateEvidence,
    pub reasons: Vec<EvidenceReason>,
    pub seeds: Vec<SeedOrigin>,
    pub refinement: RefinementTermination,
}

/// One to five finite candidates for every numerically finite request.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentSearchResult {
    pub candidates: Vec<AlignmentCandidate>,
    pub completion: Completion,
    pub input_check: InputCheck,
    pub work: SearchWork,
    pub provenance: SearchProvenance,
}

impl SearchSettings {
    pub fn for_profile(profile: SearchProfile) -> Self {
        Self {
            normal_policy: NormalPolicy::Match,
            profile,
            top_k: 5,
            reference_regions: RegionPolicy::AllEligible,
            wall_limit: Duration::from_secs(match profile {
                SearchProfile::Standard => 10,
                SearchProfile::Local => 5,
            }),
        }
    }
}
impl Default for SearchSettings {
    fn default() -> Self {
        Self::for_profile(SearchProfile::Standard)
    }
}

/// A borrowed mesh and its finite authored frame; geometry is never mutated.
#[derive(Clone, Copy, Debug)]
pub struct MeshInput<'a> {
    pub soup: Soup<'a>,
    pub world_from_local: DAffine3,
    pub revision: u64,
}
#[derive(Clone, Copy, Debug)]
pub struct PointPair {
    pub moving_local: DVec3,
    pub fixed_local: DVec3,
    pub normals_local: Option<[DVec3; 2]>,
}
/// Complete immutable registration input. Empty seed list starts at identity.
#[derive(Clone, Copy, Debug)]
pub struct AlignmentInput<'a> {
    pub moving: MeshInput<'a>,
    pub fixed: MeshInput<'a>,
    /// Optional operator constraints; an unusable set is reported, not fatal.
    pub landmarks: &'a [PointPair],
    pub seeds: &'a [Rigid],
}
