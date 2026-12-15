//! Result types for scan-to-scan registration, in millimeters; missing evidence is explicit.

use std::time::Duration;

use crate::search_input::SearchSettings;
use crate::{FitRejection, Rigid};

/// Evidence class of a candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Confidence {
    Verified,
    /// Support and agreement cutoffs met, but not every verification cutoff.
    Probable,
    /// Motion is unobservable or a rival is close.
    Ambiguous,
    #[default]
    Weak,
}

/// How the search ended; independent of pose confidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    Complete,
    Deadline,
    Cancelled,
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
    NotEvaluated,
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

/// Family and ordinal naming one proposal.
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
    /// The plane system gave no step.
    Singular,
    /// A step produced a non-finite pose.
    NumericalTrialRejected,
    Cancelled,
    Deadline,
}

/// Explanations retained with the pose; none authorize scene edits.
#[derive(Clone, Debug, PartialEq)]
pub enum EvidenceReason {
    InsufficientSupport,
    /// The common surface or its drift leaves the motion undetermined.
    UnobservableMotion,
    /// The nearest rival is within the required score gap.
    CloseRival,
    /// Too little nearby surface faces as the policy asks.
    PolicyConflict,
    /// Size trend exceeds one percent.
    SuspectedUnitsOrDeformation,
    MissingNormals,
    UnvalidatedInput,
    BudgetExhausted,
    InvalidSeed,
    LandmarkRejected(FitRejection),
    /// The score lead over rivals is unmeasured, interrupted, or unexplored.
    UniquenessNotEstablished,
    InvalidTopology,
}

/// Area-weighted residual statistics in millimeters.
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
    /// Eligible surface area of each scan in square mm, moving then fixed.
    pub eligible_area_mm2: Metric<[f64; 2]>,
    pub original_surface_exact: [bool; 2],
    pub coverage_02: Metric<[f64; 2]>,
    pub coverage_05: Metric<[f64; 2]>,
    pub common_area_mm2: Metric<f64>,
    /// Capped at one.
    pub overlap_smaller: Metric<f64>,
    pub euclidean_mm: Metric<ResidualSummary>,
    pub inlier_ratio: Metric<f64>,
    /// Distinct 1 mm cells with a corresponding point; the smaller direction.
    pub effective_cells: Metric<u32>,
    pub orientation_fraction: Metric<f64>,
    pub reciprocal_fraction: Metric<f64>,
    /// Six information eigenvalues, ascending from weakest.
    pub info_eigenvalues: Metric<[f64; 6]>,
    pub info_eigenvectors: Metric<[[f64; 6]; 6]>,
    /// Directions the common surface leaves unconstrained.
    pub weak_twists: Vec<[f64; 6]>,
    /// Lead over the strongest rival as a share of own score; missing when the score is not positive.
    pub rival_gap: Metric<f64>,
    /// Held-out RMS over seating RMS, the seating RMS floored at 0.02 mm.
    pub holdout_ratio: Metric<f64>,
    /// Largest center drift (mm) and turn (degrees) when each eighth of the surface is left out.
    pub jackknife_mm_deg: Metric<[f64; 2]>,
    /// Ranking objective: reciprocal common area with a standoff falloff.
    pub score: Metric<f64>,
    /// Signed relative size change of the moving surface fitting the fixed one, as a share of size.
    pub size_trend: Metric<f64>,
    /// Whether holdout and jackknife both completed and no stop had occurred when ranking began.
    pub verification_complete: bool,
    pub holdout_complete: bool,
    pub jackknife_complete: bool,
    /// Whether no stop had occurred when ranking began.
    pub rival_probes_complete: bool,
}

/// Starts and survivors of one seed family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FamilyEvidence {
    pub family: SeedOrigin,
    pub examined: u32,
    pub retained: u32,
}

/// Work counts; elapsed time is reported but not reproducible.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SearchWork {
    pub families: Vec<FamilyEvidence>,
    pub examined_poses: u64,
    pub retained_poses: u32,
    pub iterations: u64,
    /// Elapsed time since `SearchControl` started, including validation.
    pub elapsed: Duration,
}

/// Versioned interpretation of a result, independent of scene authority.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchProvenance {
    /// Settings after the pose cap was clamped.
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
    /// Best first, one to five.
    pub candidates: Vec<AlignmentCandidate>,
    pub completion: Completion,
    pub input_check: InputCheck,
    pub work: SearchWork,
    pub provenance: SearchProvenance,
}
