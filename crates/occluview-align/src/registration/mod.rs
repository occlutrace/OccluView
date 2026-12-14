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
    /// Seed family that proposed the start.
    pub origin: SeedOrigin,
    /// Ordinal of the start within its seed family.
    pub proposal: u32,
    /// Evidence measured for the seated pose.
    pub evidence: CandidateEvidence,
    /// Why seating ended.
    pub termination: RefinementTermination,
}

/// Outcome of one registration search.
#[derive(Default)]
pub(crate) struct SearchResult {
    /// Best first; empty only when a scan has no usable surface or the search
    /// stopped before its starts.
    pub found: Vec<SeatedPose>,
    /// Why the search stopped or refused to start; `None` when neither happened.
    pub stopped: Option<Completion>,
    /// Eligible surface area of each scan in square mm, moving then fixed.
    pub areas: [f64; 2],
    /// Triangles left out for naming a missing vertex, moving then fixed.
    pub omitted: [usize; 2],
    /// Each seed family with the number of proposals it offered.
    pub examined: Vec<(SeedOrigin, u32)>,
    /// Seating rounds taken over all starts.
    pub rounds: u64,
    /// Whether each scan's complete triangle index has coherent winding and a
    /// usable normal frame, moving then fixed; `None` when no complete index was
    /// built.
    pub coherent: [Option<bool>; 2],
    /// Why the landmark fit was refused, when landmarks were given.
    pub landmark_rejection: Option<FitRejection>,
}
