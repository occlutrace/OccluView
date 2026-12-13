#![allow(clippy::panic)]

use super::*;

use super::polygon_tests::{dense_lasso_fixture, lasso_over_dense_mesh};

// Intentional test diagnostics: the perf smoke reports its measured wall times
// to the test log (the crate otherwise denies stray prints).
#[allow(clippy::print_stderr)]
/// Wall-clock smoke for the outline bbox prune; ignored by default. Run:
/// `cargo test -p occluview-app --lib -- --ignored dense_lasso_prune`.
/// A regional lasso (r=55) must be at least twice as fast as one covering half
/// the mesh (r=120). The check is a ratio because an absolute ceiling cannot
/// detect a disabled prune when both cases scan the full mesh. Baseline on the
/// 12-core dev box (load 6): 29 ms vs 116 ms, ratio 3.9 against the 2.0 needed.
#[test]
#[ignore = "wall-clock smoke: run deliberately, on a quiet machine"]
fn dense_lasso_prune_keeps_a_regional_lasso_twice_as_fast() {
    let (scene, layer_id, camera, viewport) = dense_lasso_fixture();

    // Alternate case order across samples, then compare medians so scheduler noise
    // does not decide the pruning assertion.
    let mut regional_samples = [std::time::Duration::ZERO; 5];
    let mut wide_samples = [std::time::Duration::ZERO; 5];
    for sample in 0..5 {
        let cases = if sample % 2 == 0 {
            [("regional", 55.0_f32), ("wide", 120.0_f32)]
        } else {
            [("wide", 120.0_f32), ("regional", 55.0_f32)]
        };
        for &(label, radius) in &cases {
            let started = std::time::Instant::now();
            let _ = lasso_over_dense_mesh(&scene, layer_id, &camera, viewport, radius);
            let elapsed = started.elapsed();
            if label == "regional" {
                regional_samples[sample] = elapsed;
            } else {
                wide_samples[sample] = elapsed;
            }
        }
    }

    regional_samples.sort_unstable();
    wide_samples.sort_unstable();
    let regional = regional_samples[2];
    let wide = wide_samples[2];
    eprintln!("perf: regional lasso {regional:?}, wide lasso {wide:?}");
    assert!(
        wide > regional * 2,
        "the regional median {regional:?} is not less than half the wide median \
         {wide:?}; the outline bbox is not pruning"
    );
}
