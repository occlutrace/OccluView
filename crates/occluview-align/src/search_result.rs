//! Result types for scan-to-scan registration, in millimeters.
//!
//! A pose corrects the snapshotted moving frame; missing evidence is explicit, never zero.

use std::time::Duration;

use crate::search_input::SearchSettings;
use crate::{FitRejection, Rigid};

/// Evidence class of a candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Confidence {
    /// Every cutoff met with complete verification.
    Verified,
    /// Support and agreement cutoffs met, but not every verification cutoff.
    Probable,
    /// Evidence exists but motion is unobservable or a rival is close.
    Ambiguous,
    /// No evidence, an unmet cutoff, or a blocking reason; the default.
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
    /// Size trend exceeds one percent.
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
    /// The score lead over rivals is unmeasured, interrupted, or unexplored.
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

/// Whether an independent evidence pass completed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PassStatus {
    /// The pass did not finish.
    #[default]
    Incomplete,
    /// The pass finished.
    Complete,
}

impl PassStatus {
    /// True only when the pass finished.
    #[must_use]
    pub const fn is_complete(self) -> bool {
        matches!(self, Self::Complete)
    }
}

/// What one pose is worth: the common region within 0.5 mm, facing as the policy asks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CandidateEvidence {
    /// Eligible surface area of each scan in square mm, moving then fixed.
    pub eligible_area_mm2: Metric<[f64; 2]>,
    /// True when the scan's exact surface index was built, false when it fell back to the
    /// fine cloud; moving then fixed.
    pub original_surface_exact: [bool; 2],
    /// Share of each eligible area within 0.2 mm and facing as the policy asks, moving then fixed.
    pub coverage_02: Metric<[f64; 2]>,
    /// Share of each eligible area within 0.5 mm and facing as the policy asks, moving then fixed.
    pub coverage_05: Metric<[f64; 2]>,
    /// Smaller of the two common areas in square mm.
    pub common_area_mm2: Metric<f64>,
    /// Common area over the smaller eligible area, capped at one.
    pub overlap_smaller: Metric<f64>,
    /// Area-weighted residual distances over the common surface.
    pub euclidean_mm: Metric<ResidualSummary>,
    /// Share of common area seated within 0.2 mm across both directions.
    pub inlier_ratio: Metric<f64>,
    /// Distinct 1 mm cells with a corresponding point; the smaller direction.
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
    /// Score lead over the strongest rival, kept poses and dropped shortlist starts included,
    /// as a share of own score; missing when the score is not positive.
    pub rival_gap: Metric<f64>,
    /// Held-out RMS over seating RMS, the seating RMS floored at 0.02 mm.
    pub holdout_ratio: Metric<f64>,
    /// Largest center drift (mm) and turn (degrees) when each eighth of the surface is left out.
    pub jackknife_mm_deg: Metric<[f64; 2]>,
    /// Common area of both directions with a falloff by standoff; the ranking objective.
    pub score: Metric<f64>,
    /// Signed relative size change of the moving surface fitting the fixed one, as a share of size.
    pub size_trend: Metric<f64>,
    /// Whether holdout and jackknife both completed and the search had not stopped when
    /// ranking began.
    pub verification: PassStatus,
    /// Whether residual RMS was available for both training and held-out probes.
    pub holdout: PassStatus,
    /// Whether the leave-one-octant seatings produced a drift.
    pub jackknife: PassStatus,
    /// Whether no stop had occurred when ranking began.
    pub rival_probes: PassStatus,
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

/// Work counts; elapsed time is reported but not reproducible.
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
    /// Elapsed time on `SearchControl` since its start, including validation.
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
