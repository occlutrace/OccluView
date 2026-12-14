//! Searches for the rigid motion that brings a moving scan onto a fixed one.

mod cloud;
mod consensus;
mod descriptor;
mod evidence;
pub(crate) mod horn;
mod matching;
mod pipeline;
mod seat;
mod solve;
mod starts;
mod surface;

use crate::{CandidateEvidence, Completion, FitRejection, Rigid, RefinementTermination, SeedOrigin};
pub(crate) use pipeline::register;

/// A start after seating, with the evidence read for it.
pub(crate) struct SeatedPose {
    /// Correction of the moving scan's authored placement.
    pub pose: Rigid,
    pub origin: SeedOrigin,
    pub proposal: u32,
    pub evidence: CandidateEvidence,
    pub termination: RefinementTermination,
}

/// Outcome of one registration search.
#[derive(Default)]
pub(crate) struct SearchResult {
    /// Best first; empty when a scan has no usable surface or the search stopped early.
    pub found: Vec<SeatedPose>,
    pub stopped: Option<Completion>,
    /// Eligible surface area of each scan in square mm, moving then fixed.
    pub areas: [f64; 2],
    pub omitted: [usize; 2],
    pub examined: Vec<(SeedOrigin, u32)>,
    pub rounds: u64,
    /// Whether each scan's index has coherent winding and a usable normal frame;
    /// `None` when none was built.
    pub coherent: [Option<bool>; 2],
    pub landmark_rejection: Option<FitRejection>,
}
