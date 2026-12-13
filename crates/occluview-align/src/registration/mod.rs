//! Searches for the rigid motion that brings a moving scan onto a fixed one.
//!
//! Scans that are only partly alike share no centre, no extent and no
//! outline, so nothing here assumes them. Both scans are read as even
//! clouds; look-alike points vote on motions; the given placement, landmarks,
//! seeds and principal frames join the votes; poses are seated coarse to fine,
//! then on the triangles, and scored in both directions. Work order is fixed,
//! so equal input gives an equal result unless stopped; a stopped search
//! returns the poses it has, each with the evidence it could still read.

mod cloud;
mod consensus;
mod descriptor;
mod evidence;
pub(crate) mod horn;
mod matching;
mod search;
mod seat;
mod solve;
mod starts;
mod surface;

use crate::{CandidateEvidence, Completion, FitRejection, Rigid, RefinementTermination, SeedOrigin};
pub(crate) use search::register;

/// One seated pose and what it is worth.
pub(crate) struct SeatedPose {
    /// Correction of the moving scan's authored placement.
    pub pose: Rigid,
    pub origin: SeedOrigin,
    /// Ordinal among the motions of its origin.
    pub proposal: u32,
    pub evidence: CandidateEvidence,
    pub termination: RefinementTermination,
}

/// The outcome of one search.
#[derive(Default)]
pub(crate) struct SearchResult {
    /// Best first; never empty when both surfaces are usable and the search
    /// reached its starts.
    pub found: Vec<SeatedPose>,
    /// Why the search ended early, if it did.
    pub stopped: Option<Completion>,
    /// Eligible areas of the moving and the fixed scan.
    pub areas: [f64; 2],
    /// Triangles of the moving and the fixed scan left out for naming a
    /// vertex the scan does not have.
    pub omitted: [usize; 2],
    /// Motions examined per origin.
    pub examined: Vec<(SeedOrigin, u32)>,
    /// Seating rounds taken in all.
    pub rounds: u64,
    /// Whether the triangles of the moving and the fixed scan face one way
    /// across shared edges; unknown when the triangles were not indexed.
    pub coherent: [Option<bool>; 2],
    /// Why the operator's landmarks gave no motion, if they did not.
    pub landmark_rejection: Option<FitRejection>,
}

#[cfg(test)]
mod tests {
    use super::search::spacings;

    #[test]
    fn cloud_spacings_follow_the_areas() {
        // An arch against an arch: the finest spacings.
        assert_eq!(spacings([4_000., 5_000.]), [0.3, 1.]);
        // A small fragment against an arch: a finer coarse cloud, so the
        // fragment still has enough points to describe.
        let [fine, coarse] = spacings([400., 5_000.]);
        assert!((fine - 0.3).abs() < 1e-12);
        assert!((0.5..0.95).contains(&coarse), "{coarse}");
        // A very large surface: wider spacings, so the clouds stay bounded.
        let [fine, coarse] = spacings([200_000., 200_000.]);
        assert!(fine > 0.9 && coarse > fine, "{fine} {coarse}");
    }
}
