//! Input and result types for scan-to-scan registration, in millimeters.
//!
//! A pose corrects the snapshotted moving frame; missing evidence is explicit, never zero.

use std::time::Duration;

use glam::{DAffine3, DVec3};

use occluview_geometry::surface::Soup;

use crate::{FitRejection, Rigid};

/// Evidence class; accepting a pose does not change this class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Confidence {
    /// Every cutoff met with complete verification.
    Verified,
    /// Support and agreement cutoffs met, but not every verification cutoff.
    Probable,
    /// Evidence exists but motion is unobservable or a rival is close.
    Ambiguous,
    /// Evidence is missing, invalid, below a support or agreement cutoff, or a
    /// blocking reason is present; the default.
    #[default]
    Weak,
}

/// How the search ended; independent of pose confidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    /// Finished within the budget.
    Complete,
    /// The wall allowance ran out.
    Deadline,
    /// The caller canceled.
    Cancelled,
    /// One scan had no eligible area.
    NoUsableSurface,
    /// Input exceeded a size limit; validation and search did not run.
    ResourceLimit,
}

/// How the two surfaces' normals must agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NormalPolicy {
    /// Faces must point the same way.
    #[default]
    Match,
    /// Faces must point opposite ways.
    Opposed,
    /// Either facing is accepted.
    Unsigned,
}

/// Why a measurement is absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingReason {
    /// No area or pair reached the measure.
    NoSupport,
    /// Geometry does not determine the quantity.
    Degenerate,
    /// No value was recorded; the default.
    NotEvaluated,
}

/// Group of input scalars that validation names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputField {
    /// Moving mesh vertex positions in mm.
    MovingPositions,
    /// Fixed mesh vertex positions in mm.
    FixedPositions,
    /// Moving `world_from_local` entries.
    MovingAffine,
    /// Fixed `world_from_local` entries.
    FixedAffine,
    /// Seed quaternion components.
    SeedRotation,
    /// Seed translation in mm.
    SeedTranslation,
    /// Landmark point in the moving local frame.
    LandmarkMoving,
    /// Landmark point in the fixed local frame.
    LandmarkFixed,
    /// Landmark normal components.
    LandmarkNormals,
}

/// Why registration input was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignmentInputError {
    /// A non-finite scalar was found before searching.
    NonFinite {
        /// Group containing the scalar.
        field: InputField,
        /// Offset within that group.
        index: usize,
    },
}

/// An explicit measurement or an explicit absence of evidence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metric<T> {
    /// A computed value.
    Measured(T),
    /// Why the value is absent.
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
    /// Every scalar was checked.
    Complete,
    /// Validation did not finish.
    Partial {
        /// Scalars checked before validation stopped.
        checked: usize,
        /// Scalars supplied in total.
        total: usize,
    },
}

/// Where a candidate's motion came from (order defines family ids).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedOrigin {
    /// Identity or a caller-supplied seed.
    Start,
    /// Fit to the operator's landmark pairs.
    Landmarks,
    /// Look-alike places facing the same way.
    FeatureSame,
    /// Look-alike places facing opposite ways.
    FeatureOpposed,
    /// Principal axes of the two clouds aligned.
    PrincipalFrame,
}

/// Family and ordinal naming one proposal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CandidateId {
    /// Seed origin as its family index.
    pub family: u8,
    /// Ordinal within the family.
    pub proposal: u32,
}

/// How the seating of a pose ended; independent of pose confidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RefinementTermination {
    /// Seating never began.
    #[default]
    NotStarted,
    /// A step fell below the settled threshold.
    StepSmall,
    /// The round allowance ran out.
    IterationLimit,
    /// Too few weighted pairs to step.
    NoCorrespondences,
    /// The plane system gave no step.
    Singular,
    /// A step produced a non-finite pose.
    NumericalTrialRejected,
    /// The caller canceled.
    Cancelled,
    /// The wall allowance ran out.
    Deadline,
}

/// Explanations retained with the pose; none authorize scene edits.
#[derive(Clone, Debug, PartialEq)]
pub enum EvidenceReason {
    /// A support measurement is missing, invalid, or below its cutoff.
    InsufficientSupport,
    /// The common surface or its drift leaves the motion undetermined.
    UnobservableMotion,
    /// The nearest rival is within the required score gap.
    CloseRival,
    /// Too little nearby surface faces as the policy asks.
    PolicyConflict,
    /// Size trend exceeds one percent, suggesting units or deformation.
    SuspectedUnitsOrDeformation,
    /// Some normals are missing or inconsistent.
    MissingNormals,
    /// Not every input scalar was checked.
    UnvalidatedInput,
    /// The search stopped before all work finished.
    BudgetExhausted,
    /// A seed rotation had zero length.
    InvalidSeed,
    /// The landmark fit was rejected; the reason is retained.
    LandmarkRejected(FitRejection),
    /// No firm score lead over rivals was measured.
    UniquenessNotEstablished,
    /// Some triangles named vertices outside the mesh.
    InvalidTopology,
}

/// Area-weighted residual statistics in millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResidualSummary {
    /// Median residual in mm, area-weighted.
    pub median: f64,
    /// Root-mean-square residual in mm, area-weighted.
    pub rms: f64,
    /// 95th percentile residual in mm, area-weighted.
    pub p95: f64,
}

/// What one pose is worth: the common region within 0.5 mm, facing as the policy asks.
#[derive(Clone, Debug, Default, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent evidence passes have separate completeness invariants"
)]
pub struct CandidateEvidence {
    /// Eligible surface area of each scan in square mm, moving then fixed.
    pub eligible_area_mm2: Metric<[f64; 2]>,
    /// Whether each scan was measured on its triangles (true) or an even cloud
    /// (false), moving then fixed.
    pub original_surface_exact: [bool; 2],
    /// Share of each eligible area seated within 0.2 mm and facing as the
    /// policy asks, moving then fixed.
    pub coverage_02: Metric<[f64; 2]>,
    /// Share of each eligible area within 0.5 mm and facing as the policy
    /// asks, moving then fixed.
    pub coverage_05: Metric<[f64; 2]>,
    /// Smaller of the two common areas in square mm.
    pub common_area_mm2: Metric<f64>,
    /// Common area over the smaller eligible area, capped at one.
    pub overlap_smaller: Metric<f64>,
    /// Area-weighted residual distances over the common surface.
    pub euclidean_mm: Metric<ResidualSummary>,
    /// Share of common area seated within 0.2 mm across both directions.
    pub inlier_ratio: Metric<f64>,
    /// Fewer grid cells the two readings occupy.
    pub effective_cells: Metric<u32>,
    /// Share of nearby area within 0.5 mm whose normals face as the policy asks.
    pub orientation_fraction: Metric<f64>,
    /// Share of the larger common area that is common in both directions.
    pub reciprocal_fraction: Metric<f64>,
    /// Six information eigenvalues, ascending from weakest.
    pub info_eigenvalues: Metric<[f64; 6]>,
    /// Eigenvectors matching `info_eigenvalues`.
    pub info_eigenvectors: Metric<[[f64; 6]; 6]>,
    /// Directions the common surface leaves unconstrained.
    pub weak_twists: Vec<[f64; 6]>,
    /// Score lead over the best rival as a share of own score, capped at one.
    pub rival_gap: Metric<f64>,
    /// RMS over probes not used for seating over the RMS of those used, with
    /// the used RMS floored at 0.02 mm.
    pub holdout_ratio: Metric<f64>,
    /// Largest center drift (mm) and turn (degrees) when each eighth of the surface is left out.
    pub jackknife_mm_deg: Metric<[f64; 2]>,
    /// Common area of both directions with a falloff by standoff; the ranking objective.
    pub score: Metric<f64>,
    /// Relative size change needed to fit, as a share of surface size.
    pub size_trend: Metric<f64>,
    /// Whether holdout and jackknife measures both finished within the budget.
    pub verification_complete: bool,
    /// Whether residual RMS was available for both training and held-out probes.
    pub holdout_complete: bool,
    /// Whether the leave-one-octant seatings produced a drift.
    pub jackknife_complete: bool,
    /// Whether no stop had occurred when ranking began.
    pub rival_probes_complete: bool,
}

/// How wide a search to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchProfile {
    /// All seed families with full verification.
    #[default]
    Standard,
    /// Only the caller's seeds and landmarks (identity when no seed is given),
    /// with no look-alike or principal-frame starts; never Verified.
    Local,
}

/// Which triangles may match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RegionPolicy {
    /// Every unmasked triangle.
    #[default]
    AllEligible,
    /// Selects every unmasked triangle, like `AllEligible`; no separate region
    /// input exists.
    ReferenceRoi,
}

/// Policies and budget for one search.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchSettings {
    /// How the surfaces' normals must agree.
    pub normal_policy: NormalPolicy,
    /// How wide a search to run.
    pub profile: SearchProfile,
    /// Returned pose cap, effective range 1 through 5.
    pub top_k: usize,
    /// Which triangles may match.
    pub reference_regions: RegionPolicy,
    /// Wall allowance including validation.
    pub wall_limit: Duration,
}

/// Starts and survivors of one seed family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FamilyEvidence {
    /// Seed origin whose starts these counts cover.
    pub family: SeedOrigin,
    /// Starts proposed for the family.
    pub examined: u32,
    /// Poses kept from the family.
    pub retained: u32,
}

/// Completed work counts; elapsed wall time is reported but not reproducible.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SearchWork {
    /// Counts per seed family.
    pub families: Vec<FamilyEvidence>,
    /// Starts proposed across all families.
    pub examined_poses: u64,
    /// Poses kept in the result.
    pub retained_poses: u32,
    /// Seating rounds taken.
    pub iterations: u64,
    /// Wall time spent including validation.
    pub elapsed: Duration,
}

/// Versioned interpretation of a result, independent of scene authority.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchProvenance {
    /// Settings after the pose cap was clamped.
    pub settings: SearchSettings,
    /// Identifier of the fixed threshold set.
    pub threshold_set_id: &'static str,
    /// Version of the search algorithm.
    pub algorithm_version: u32,
    /// Revision counters of the moving and fixed inputs.
    pub input_revisions: [u64; 2],
    /// Whether each input carried an exclusion mask, moving then fixed.
    pub masked: [bool; 2],
}

/// Finite proper rigid correction of the snapshotted moving input frame.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentCandidate {
    /// Family and ordinal of the proposal.
    pub id: CandidateId,
    /// Correction; absolute scene affine is pose times authored affine.
    pub pose: Rigid,
    /// Evidence class assigned after classification.
    pub confidence: Confidence,
    /// Measurements behind the confidence class.
    pub evidence: CandidateEvidence,
    /// Explanations retained for this pose.
    pub reasons: Vec<EvidenceReason>,
    /// Seed origin that produced the pose.
    pub seeds: Vec<SeedOrigin>,
    /// How the seating ended.
    pub refinement: RefinementTermination,
}

/// One to five finite candidates for every numerically finite request.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentSearchResult {
    /// Best first, one to five.
    pub candidates: Vec<AlignmentCandidate>,
    /// How the search ended.
    pub completion: Completion,
    /// How much input validation finished.
    pub input_check: InputCheck,
    /// Counts and time spent.
    pub work: SearchWork,
    /// Settings and input identity behind the result.
    pub provenance: SearchProvenance,
}

impl SearchSettings {
    /// Settings for `profile` with the default policy, five poses, and its wall allowance.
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

/// A borrowed mesh and its authored local-to-world frame; non-finite scalars
/// are rejected by input validation. Geometry is never mutated.
#[derive(Clone, Copy, Debug)]
pub struct MeshInput<'a> {
    /// Borrowed geometry; never mutated.
    pub soup: Soup<'a>,
    /// Authored local-to-world frame.
    pub world_from_local: DAffine3,
    /// Caller revision counter for this geometry.
    pub revision: u64,
}

/// One landmark correspondence in the two local frames.
#[derive(Clone, Copy, Debug)]
pub struct PointPair {
    /// Moving point in the moving local frame, in mm.
    pub moving_local: DVec3,
    /// Matching fixed point in the fixed local frame, in mm.
    pub fixed_local: DVec3,
    /// Optional outward normals in each local frame, moving then fixed.
    pub normals_local: Option<[DVec3; 2]>,
}

/// Complete immutable registration input. Empty seed list starts at identity.
#[derive(Clone, Copy, Debug)]
pub struct AlignmentInput<'a> {
    /// Scan to correct.
    pub moving: MeshInput<'a>,
    /// Scan that stays put.
    pub fixed: MeshInput<'a>,
    /// Optional operator constraints; an unusable set is reported, not fatal.
    pub landmarks: &'a [PointPair],
    /// Caller seed poses; an empty slice starts at identity.
    pub seeds: &'a [Rigid],
}
