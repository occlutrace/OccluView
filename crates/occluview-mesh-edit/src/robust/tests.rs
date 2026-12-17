use super::*;
use std::collections::BTreeSet;

#[test]
fn every_robust_csg_error_variant_renders_an_operator_message() {
    let variants = [
        RobustCsgError::InvalidInput {
            reason: "the mesh has no triangles".to_string(),
        },
        RobustCsgError::Kernel {
            reason: "the native kernel refused the input".to_string(),
        },
        RobustCsgError::UnexpectedComponents { components: 3 },
        RobustCsgError::SeparatorMiss,
        RobustCsgError::KerfSpanningComponent { component: 1 },
        RobustCsgError::SeparatorClearanceLost,
        RobustCsgError::AmbiguousShellWinding {
            shell: 0,
            reason: "the shell is inward".to_string(),
        },
        RobustCsgError::InvalidTransform {
            reason: "the transform is singular".to_string(),
        },
    ];
    for variant in &variants {
        let message = variant.to_string();
        assert!(!message.trim().is_empty(), "empty message for {variant:?}");
        assert!(
            !message.contains("occlu-") && !message.contains("occlu_"),
            "operator message names an internal crate: {message:?}"
        );
    }
    let messages = variants
        .iter()
        .map(ToString::to_string)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        messages.len(),
        variants.len(),
        "two variants render the same operator message"
    );
}
