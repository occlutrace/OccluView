//! A physically scaled scan stays below `Probable` confidence.
#![expect(clippy::unwrap_used, reason = "a failed search fails the test")]
mod support;

use std::time::Duration;

use occluview_align::{
    search_alignment, CancelFlag, Completion, Confidence, EvidenceReason, SearchControl,
    SearchSettings,
};

use support::{alignment_input, arch, operators};

/// Wall allowance for this check. A safety timeout, not a performance budget.
const TEST_SEARCH_SAFETY_ALLOWANCE: Duration = Duration::from_secs(600);

#[test]
fn incomplete_scale_conflict_cannot_publish_probable() {
    let spec = arch::ArchSpec {
        grid: [40, 10],
        asymmetry_seed: 1,
        ..arch::ArchSpec::default()
    };
    let fixed = arch::dental_arch(&spec);
    // A uniform 10% scale difference is the suspected unit conflict.
    let moving = operators::scale_geometry(&operators::resample_density(&fixed, 1.), 1.1);
    let result = search_alignment(
        &alignment_input(moving.soup(), fixed.soup()),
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
