//! A physically scaled scan stays below `Probable` confidence.
#![allow(clippy::unwrap_used)]
mod support;

use std::time::Duration;
use occluview_align::{
    CancelFlag, Completion, Confidence, EvidenceReason, SearchControl, SearchSettings,
};

const TEST_SEARCH_SAFETY_ALLOWANCE: Duration = Duration::from_secs(600);

#[test]
fn incomplete_scale_conflict_cannot_publish_probable() {
    let spec = support::arch::ArchSpec {
        grid: [40, 10],
        asymmetry_seed: 1,
        ..support::arch::ArchSpec::default()
    };
    let fixed = support::arch::dental_arch(&spec);
    let moving =
        support::operators::scale_geometry(&support::operators::resample_density(&fixed, 1.), 1.1);
    let result = occluview_align::search_alignment(
        &support::alignment_input(moving.soup(), fixed.soup()),
        &SearchSettings {
            wall_limit: TEST_SEARCH_SAFETY_ALLOWANCE,
            ..SearchSettings::default()
        },
        &SearchControl::new(CancelFlag::new(), TEST_SEARCH_SAFETY_ALLOWANCE),
    )
    .unwrap();
    assert!(!result.candidates.is_empty());
    assert_eq!(result.completion, Completion::Complete);
    assert!(result.candidates[0]
        .reasons
        .contains(&EvidenceReason::SuspectedUnitsOrDeformation));
    assert!(result.candidates.iter().all(|candidate| {
        candidate.pose.is_finite()
            && matches!(
                candidate.confidence,
                Confidence::Weak | Confidence::Ambiguous
            )
    }));
}
