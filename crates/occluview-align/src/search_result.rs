//! Result types for scan-to-scan registration, in millimetres.
//!
//! A pose is a rigid correction of the snapshotted moving frame. Absent evidence
//! is reported as missing, never as zero.

use crate::{FitRejection, Rigid, Soup};
use glam::{DAffine3, DVec3};
use std::time::Duration;

/// Evidence class; accepting a pose does not change this class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Confidence {
    /// Complete independent geometric verification.
    Verified,
    /// Useful supported geometry with remaining uncertainty.
    Probable,
    /// Supported geometry permits competing motions.
    Ambiguous,
    /// Insufficient independent evidence.
    #[default]
    Weak,
}

/// Why the search stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    Complete,
    Deadline,
    Cancelled,
    NoUsableSurface,
    ResourceLimit,
}

/// Correspondence orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NormalPolicy {
    #[default]
    Match,
    Opposed,
    /// Either facing; both are searched.
    Unsigned,
}

/// Why a measurement is unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingReason {
    NoSupport,
    Degenerate,
    NotEvaluated,
}

/// Numeric field and side for an invalid input.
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

/// The only numeric hard error; indices address scalars in the named field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignmentInputError {
    /// Encountered a NaN or infinity, including in excluded geometry.
    NonFinite {
        field: InputField,
        /// Scalar index within that field (seeds/normals are flattened).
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
    /// All supplied numeric fields have been checked.
    Complete,
    /// Validation ended before the remaining scalars were read.
    Partial {
        checked: usize,
        /// Total scalar count, saturated if necessary.
        total: usize,
    },
}

/// Where a candidate's motion came from (order defines family ids).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedOrigin {
    /// Current placement, or a caller's seed.
    Start,
    Landmarks,
    /// Look-alike places, surfaces facing the same way.
    FeatureSame,
    /// Look-alike places, surfaces facing opposite ways.
    FeatureOpposed,
    PrincipalFrame,
}

/// Stable family and proposal ordinals.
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
    /// The two surfaces differ in size: other units, or a deformed object.
    SuspectedUnitsOrDeformation,
    /// Triangles of a scan do not face one way; its normals are unreliable.
    MissingNormals,
    UnvalidatedInput,
    BudgetExhausted,
    /// Finite zero seed quaternion was replaced with identity.
    InvalidSeed,
    LandmarkRejected(FitRejection),
    UniquenessNotEstablished,
    InvalidTopology,
}

/// Residual statistics on the stated population, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResidualSummary {
    /// Area-weighted median.
    pub median: f64,
    /// Area-weighted RMS.
    pub rms: f64,
    /// Area-weighted 95th percentile.
    pub p95: f64,
}

/// What one pose is worth. The common region is the surface of either scan
/// within 0.5 mm of the other and facing the way the normal policy asks.
#[derive(Clone, Debug, Default, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent evidence passes have separate completeness invariants"
)]
pub struct CandidateEvidence {
    /// Moving/fixed eligible areas.
    pub eligible_area_mm2: Metric<[f64; 2]>,
    /// Whether each scan was read on its triangles or an even cloud, moving then fixed.
    pub original_surface_exact: [bool; 2],
    /// Moving/fixed share of eligible area within 0.2 mm of the other scan.
    pub coverage_02: Metric<[f64; 2]>,
    /// Moving/fixed share of eligible area within 0.5 mm of the other scan.
    pub coverage_05: Metric<[f64; 2]>,
    /// Lesser of the two directions' common area, in square millimetres.
    pub common_area_mm2: Metric<f64>,
    /// Common area divided by the smaller eligible area.
    pub overlap_smaller: Metric<f64>,
    /// Distances over the common region, both directions.
    pub euclidean_mm: Metric<ResidualSummary>,
    /// Common area within 0.2 mm divided by common area.
    pub inlier_ratio: Metric<f64>,
    /// Lesser directional count of occupied 1 mm cells of the common region.
    pub effective_cells: Metric<u32>,
    /// Common area divided by all area within 0.5 mm, whichever way it faces.
    pub orientation_fraction: Metric<f64>,
    /// Lesser directional common area divided by the greater.
    pub reciprocal_fraction: Metric<f64>,
    /// Area-weighted plane information of the common region, as rising eigenvalues.
    pub info_eigenvalues: Metric<[f64; 6]>,
    /// The eigenvectors paired with `info_eigenvalues`.
    pub info_eigenvectors: Metric<[[f64; 6]; 6]>,
    /// Motions the common region does not constrain.
    pub weak_twists: Vec<[f64; 6]>,
    /// Share by which this pose's score exceeds its best rival's.
    pub rival_gap: Metric<f64>,
    /// RMS over probes that did not seat the pose over those that did, floored at 0.02 mm.
    pub holdout_ratio: Metric<f64>,
    /// Largest centre drift (mm) and turn (degrees) when each eighth of the surface is left out.
    pub jackknife_mm_deg: Metric<[f64; 2]>,
    /// Common area of both directions with a falloff by standoff; the ranking objective.
    pub score: Metric<f64>,
    /// Fractional growth of the moving surface that would improve the fit; zero for scans of one object.
    pub size_trend: Metric<f64>,
    pub verification_complete: bool,
    pub holdout_complete: bool,
    pub jackknife_complete: bool,
    pub rival_probes_complete: bool,
}

/// Search domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchProfile {
    #[default]
    Standard,
    /// The neighbourhood of the given placements only; never Verified.
    Local,
}

/// Meaning of eligible registration geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RegionPolicy {
    /// All geometry remaining after exclusion masks.
    #[default]
    AllEligible,
    /// Operator reference region; outside remains measurable.
    ReferenceRoi,
}

/// Caller choices for one search.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchSettings {
    /// Correspondence facing rule.
    pub normal_policy: NormalPolicy,
    pub profile: SearchProfile,
    /// Returned pose cap, effective range 1 through 5.
    pub top_k: usize,
    pub reference_regions: RegionPolicy,
    /// Wall allowance including validation.
    pub wall_limit: Duration,
}

/// Motions of one origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FamilyEvidence {
    pub family: SeedOrigin,
    pub examined: u32,
    pub retained: u32,
}

/// Completed work; elapsed wall time is not part of the deterministic result.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SearchWork {
    /// Motions examined and candidates returned, per origin.
    pub families: Vec<FamilyEvidence>,
    pub examined_poses: u64,
    pub retained_poses: u32,
    pub iterations: u64,
    pub elapsed: Duration,
}

/// Versioned interpretation of a result, independent of scene authority.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchProvenance {
    /// Settings in effect, after clamping.
    pub settings: SearchSettings,
    /// Version of the physical evidence thresholds.
    pub threshold_set_id: &'static str,
    /// Algorithm contract version.
    pub algorithm_version: u32,
    /// Caller moving/fixed revision tokens.
    pub input_revisions: [u64; 2],
    /// Whether each input carries exclusions.
    pub masked: [bool; 2],
}

/// Finite proper rigid correction of the snapshotted moving input frame.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentCandidate {
    pub id: CandidateId,
    /// Correction; absolute scene affine is pose times authored affine.
    pub pose: Rigid,
    /// Independent geometric confidence.
    pub confidence: Confidence,
    pub evidence: CandidateEvidence,
    /// Uncertainty and interruption explanations.
    pub reasons: Vec<EvidenceReason>,
    /// Where the motion came from.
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
    /// The preset of a profile, including its wall allowance.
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
    /// Authored local-to-world affine, including scale/shear if present.
    pub world_from_local: DAffine3,
    /// Caller-owned geometry/pose/mask revision token.
    pub revision: u64,
}
/// Landmark coordinates in the corresponding mesh local frames.
#[derive(Clone, Copy, Debug)]
pub struct PointPair {
    pub moving_local: DVec3,
    pub fixed_local: DVec3,
    /// Optional moving/fixed local normals.
    pub normals_local: Option<[DVec3; 2]>,
}
/// Complete immutable registration input. Empty seed list starts at identity.
#[derive(Clone, Copy, Debug)]
pub struct AlignmentInput<'a> {
    pub moving: MeshInput<'a>,
    pub fixed: MeshInput<'a>,
    /// Optional operator constraints; an unusable set is reported, not fatal.
    pub landmarks: &'a [PointPair],
    /// Optional rigid corrections of the authored moving frame.
    pub seeds: &'a [Rigid],
}
