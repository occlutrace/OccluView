use std::time::{Duration, Instant};

use super::super::super::test_fixtures::{dense_lasso_fixture, lasso_over_dense_mesh};

#[expect(
    clippy::print_stderr,
    reason = "the ignored smoke test prints its medians"
)]
#[test]
#[ignore = "wall-clock smoke: run deliberately, on a quiet machine"]
fn dense_lasso_prune_keeps_a_regional_lasso_twice_as_fast() {
    let (scene, layer_id, camera, viewport) = dense_lasso_fixture();

    // Alternate case order and compare medians to reduce scheduler noise.
    let mut regional_samples = [Duration::ZERO; 5];
    let mut wide_samples = [Duration::ZERO; 5];
    for sample in 0..5 {
        let cases = if sample % 2 == 0 {
            [("regional", 55.0_f32), ("wide", 120.0_f32)]
        } else {
            [("wide", 120.0_f32), ("regional", 55.0_f32)]
        };
        for &(label, radius) in &cases {
            let started = Instant::now();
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
