//! Searches for the rigid motion that brings a moving scan onto a fixed one.

mod cloud;
mod consensus;
mod descriptor;
mod evidence;
mod horn;
mod matching;
mod pipeline;
mod seat;
mod solve;
mod starts;
mod surface;

use crate::{
    CandidateEvidence, Completion, FitRejection, RefinementTermination, Rigid, SeedOrigin,
};
pub(crate) use horn::horn_quaternion;
pub(crate) use pipeline::register;

pub(crate) struct SeatedPose {
    pub pose: Rigid,
    pub origin: SeedOrigin,
    pub proposal: u32,
    pub evidence: CandidateEvidence,
    pub termination: RefinementTermination,
}

#[derive(Default)]
pub(crate) struct SearchResult {
    pub found: Vec<SeatedPose>,
    pub stopped: Option<Completion>,
    pub areas: [f64; 2],
    pub omitted: [usize; 2],
    pub examined: Vec<(SeedOrigin, u32)>,
    pub rounds: u64,
    pub coherent: [Option<bool>; 2],
    pub landmark_rejection: Option<FitRejection>,
}
