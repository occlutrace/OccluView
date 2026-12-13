use super::super::{Soup, SurfaceIndex};
use super::support::{awkward_mesh, brute_nearest, plane, soup};
use glam::DVec3;

#[test]
fn controlled_queries_agree_on_ten_thousand_probes() {
    use super::super::super::GeometryLimits;
    use super::super::{BuildOutcome, GeometryControl, QueryOutcome};
    let (positions, indices) = awkward_mesh();
    let mesh = soup(&positions, &indices);
    let unrestricted = SurfaceIndex::build(mesh).unwrap();
    let control = GeometryControl::new(
        super::super::super::CancelFlag::new(),
        std::time::Duration::from_secs(10),
        GeometryLimits::default(),
    );
    let BuildOutcome::Complete(index) =
        SurfaceIndex::build_controlled(mesh, glam::DAffine3::IDENTITY, &control)
    else {
        panic!("exact synthetic index");
    };
    for i in 0..10_000usize {
        let point = DVec3::new(
            super::super::radical_inverse(i + 1, 2) * 70. - 20.,
            super::super::radical_inverse(i + 1, 3) * 70. - 20.,
            super::super::radical_inverse(i + 1, 5) * 12. - 6.,
        );
        let radius = 0.1 + super::super::radical_inverse(i + 1, 7) * 15.;
        let QueryOutcome::Complete(actual) = index.nearest_controlled(point, radius, &control)
        else {
            panic!("bounded ordinary query");
        };
        let expected = unrestricted.nearest(point, radius);
        let brute = brute_nearest(&unrestricted, point, radius);
        assert_eq!(actual.map(|h| h.triangle), expected.map(|h| h.triangle));
        assert_eq!(actual.map(|h| h.on_border), expected.map(|h| h.on_border));
        assert_eq!(actual, brute);
        if let (Some(a), Some(b)) = (actual, expected) {
            assert!(a.point.distance(b.point) <= 1e-10);
        }
    }
    assert_eq!(control.counters().query_calls, 10_000);
}

#[test]
fn reusable_query_scratch_preserves_exactness_and_forgets_prior_surfaces() {
    use super::super::super::{CancelFlag, GeometryLimits, GeometryStop, QueryOutcome};
    use super::super::{GeometryControl, SurfaceQueryScratch};
    let (positions, indices) = awkward_mesh();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let shifted: Vec<_> = positions
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2] + 2.])
        .collect();
    let other = SurfaceIndex::build(soup(&shifted, &indices)).unwrap();
    let cancel = CancelFlag::new();
    let control = GeometryControl::new(
        cancel.clone(),
        std::time::Duration::from_secs(10),
        GeometryLimits::default(),
    );
    let mut scratch = SurfaceQueryScratch::new(&control).unwrap();
    for i in 0..10_000usize {
        let selected = if i % 2 == 0 { &index } else { &other };
        let point = DVec3::new(
            super::super::radical_inverse(i + 1, 2) * 70. - 20.,
            super::super::radical_inverse(i + 1, 3) * 70. - 20.,
            super::super::radical_inverse(i + 1, 5) * 12. - 6.,
        );
        let radius = 0.1 + super::super::radical_inverse(i + 1, 7) * 15.;
        assert_eq!(
            selected.nearest_with_scratch(point, radius, &mut scratch),
            QueryOutcome::Complete(brute_nearest(selected, point, radius))
        );
    }
    assert_eq!(control.counters().query_calls, 10_000);
    // Force generation wrap: no old cache entry may suppress a distance test.
    scratch.generation = u32::MAX;
    let point = DVec3::new(2., 2., 1.);
    assert_eq!(
        index.nearest_with_scratch(point, 5., &mut scratch),
        QueryOutcome::Complete(brute_nearest(&index, point, 5.))
    );
    cancel.cancel();
    assert!(matches!(
        index.nearest_with_scratch(point, 5., &mut scratch),
        QueryOutcome::Interrupted {
            reason: GeometryStop::Cancelled,
            ..
        }
    ));
    assert!(control.counters().memory_bytes > 0);
    drop(scratch);
    assert_eq!(control.counters().memory_bytes, 0);
}

#[test]
fn temporal_facet_hints_preserve_exact_queries_across_population_passes() {
    use super::super::super::{CancelFlag, GeometryLimits, GeometryStop, QueryOutcome};
    use super::super::{GeometryControl, SurfaceQueryScratch};
    let (positions, indices) = awkward_mesh();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let shifted: Vec<_> = positions
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2] + 3.])
        .collect();
    let other = SurfaceIndex::build(soup(&shifted, &indices)).unwrap();
    let control = GeometryControl::unlimited();
    let mut scratch = SurfaceQueryScratch::new(&control).unwrap();
    let mut hints = vec![None; 1000];
    for pass in 0..10 {
        let selected = if pass == 5 { &other } else { &index };
        for (i, hint) in hints.iter_mut().enumerate() {
            let point = DVec3::new(
                super::super::radical_inverse(i + 1, 2) * 40.,
                super::super::radical_inverse(i + 1, 3) * 40.,
                2. + f64::from(pass) * 0.01,
            );
            scratch.set_facet_hint(*hint);
            assert_eq!(
                selected.nearest_with_scratch(point, 8., &mut scratch),
                QueryOutcome::Complete(brute_nearest(selected, point, 8.))
            );
            *hint = scratch.facet_hint();
        }
    }
    assert_eq!(control.counters().query_calls, 10_000);
    let cancel = CancelFlag::new();
    let limited = GeometryControl::new(
        cancel.clone(),
        std::time::Duration::MAX,
        GeometryLimits::default(),
    );
    let mut scratch = SurfaceQueryScratch::new(&limited).unwrap();
    scratch.set_facet_hint(hints[0]);
    cancel.cancel();
    assert!(matches!(
        index.nearest_with_scratch(DVec3::ZERO, 8., &mut scratch),
        QueryOutcome::Interrupted {
            reason: GeometryStop::Cancelled,
            ..
        }
    ));
    drop(scratch);
    assert_eq!(limited.counters().memory_bytes, 0);
}

#[test]
fn local_query_stop_does_not_poison_later_exact_queries() {
    use super::super::super::{CancelFlag, GeometryLimits, GeometryStop, QueryOutcome};
    use super::super::GeometryControl;
    let (positions, indices) = plane(4, 1.);
    let mut index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let parent = GeometryControl::new(
        CancelFlag::new(),
        std::time::Duration::from_secs(10),
        GeometryLimits::default(),
    );
    index.set_query_control(parent.clone());
    let local = parent.with_operation_allowance(0);
    let point = DVec3::new(1.1, 1.3, 0.2);
    assert!(matches!(
        index.nearest_controlled(point, 1., &local),
        QueryOutcome::Interrupted {
            reason: GeometryStop::WorkLimit,
            ..
        }
    ));
    assert_eq!(parent.checkpoint(), None);
    assert_eq!(
        index.nearest_controlled(point, 1., &parent),
        QueryOutcome::Complete(brute_nearest(&index, point, 1.))
    );
}

#[test]
fn per_query_test_cap_does_not_stop_the_shared_control() {
    use crate::surface::{CancelFlag, GeometryControl, GeometryLimits, GeometryStop, QueryOutcome};
    let positions = [0., 0., 0., 10., 0., 0., 0., 10., 0.];
    let indices: Vec<u32> = (0..4_000).flat_map(|_| [0, 1, 2]).collect();
    let mut index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let control = GeometryControl::new(
        CancelFlag::new(),
        std::time::Duration::from_secs(10),
        GeometryLimits {
            single_query_tests: 1,
            ..GeometryLimits::default()
        },
    );
    index.set_query_control(control.clone());
    let outcome = index.nearest_controlled(DVec3::new(2., 2., 1.), 2., &control);
    assert!(matches!(
        outcome,
        QueryOutcome::Interrupted {
            reason: GeometryStop::WorkLimit,
            ..
        }
    ));
    assert_eq!(control.checkpoint(), None);
    index.set_query_control(GeometryControl::unlimited());
    assert!(index.nearest(DVec3::new(2., 2., 1.), 2.).is_some());
}

/// A dense bucket's upper bound is not exact nearest evidence.
#[test]
fn deadline_and_work_caps_are_honest_in_dense_queries() {
    use super::super::super::{CancelFlag, GeometryLimits, GeometryStop};
    use super::super::{GeometryControl, QueryOutcome};
    let positions = [0., 0., 0., 10., 0., 0., 0., 10., 0.];
    let indices: Vec<u32> = (0..20_000).flat_map(|_| [0, 1, 2]).collect();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let control = GeometryControl::new(
        CancelFlag::new(),
        std::time::Duration::from_secs(10),
        GeometryLimits::default(),
    );
    let result = index.nearest_controlled(DVec3::new(2., 2., 1.), 2., &control);
    assert!(matches!(
        result,
        QueryOutcome::Interrupted {
            best: Some(_),
            reason: GeometryStop::WorkLimit
        }
    ));
    assert_eq!(control.counters().triangle_tests, 16_384);
    assert_eq!(control.counters().query_calls, 1);
    let expired = GeometryControl::new(
        CancelFlag::new(),
        std::time::Duration::ZERO,
        GeometryLimits::default(),
    );
    assert!(matches!(
        index.nearest_controlled(DVec3::ZERO, 1., &expired),
        QueryOutcome::Interrupted {
            best: None,
            reason: GeometryStop::Deadline
        }
    ));
    assert_eq!(expired.counters().triangle_tests, 0);
    assert_eq!(index.nearest(DVec3::splat(f64::NAN), 1.), None);
}

/// Fallible memory and topology/bucket work stop before exceeding caps.
#[test]
fn deadline_and_work_caps_are_honest_in_builds() {
    use super::super::super::{CancelFlag, GeometryLimits, GeometryStop};
    use super::super::{BuildOutcome, GeometryControl};
    let (positions, indices) = plane(50, 0.5);
    for (memory_bytes, operations, expected) in [
        (4096, 80_000_000, GeometryStop::ResourceLimit),
        (256 * 1024 * 1024, 5000, GeometryStop::WorkLimit),
    ] {
        let control = GeometryControl::new(
            CancelFlag::new(),
            std::time::Duration::from_secs(10),
            GeometryLimits {
                operations,
                memory_bytes,
                ..Default::default()
            },
        );
        assert!(
            matches!(SurfaceIndex::build_controlled(soup(&positions, &indices), glam::DAffine3::IDENTITY, &control), BuildOutcome::Partial { value: None, reason } if reason == expected)
        );
        assert!(control.counters().operations <= operations);
        assert!(control.counters().peak_memory_bytes <= memory_bytes as u64);
        assert_eq!(control.counters().memory_bytes, 0);
    }
}

/// How many times a cancel that arrived too late is repeated.
const CANCEL_ATTEMPTS: usize = 16;

/// Run `work` while a thread cancels it once `due` holds; returns the delay after cancel.
fn run_then_cancel<R>(
    control: &super::super::GeometryControl,
    flag: super::super::super::CancelFlag,
    due: impl Fn(&super::super::GeometryControl) -> bool + Send,
    work: impl FnOnce() -> R,
) -> (R, std::time::Duration) {
    use std::time::{Duration, Instant};
    let (sent, received) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let echo = control.clone();
        scope.spawn(move || {
            let started = Instant::now();
            while !due(&echo) && started.elapsed() < Duration::from_secs(2) {
                std::thread::yield_now();
            }
            let at = Instant::now();
            flag.cancel();
            sent.send(at).unwrap();
        });
        let result = work();
        let terminal = Instant::now();
        let cancelled = received.recv().unwrap();
        (result, terminal.saturating_duration_since(cancelled))
    })
}

#[test]
fn cancel_every_stage_of_surface_index() {
    use super::super::super::{CancelFlag, GeometryLimits, GeometryStop};
    use super::super::{BuildOutcome, GeometryControl};
    use std::time::Duration;
    let (positions, indices) = plane(90, 0.4);
    let baseline = GeometryControl::new(
        CancelFlag::new(),
        Duration::from_secs(10),
        GeometryLimits::default(),
    );
    let BuildOutcome::Complete(index) = SurfaceIndex::build_controlled(
        soup(&positions, &indices),
        glam::DAffine3::IDENTITY,
        &baseline,
    ) else {
        panic!("baseline index");
    };
    drop(index);
    let operations = baseline.counters().operations;
    for numerator in [1, 3, 6, 8, 9] {
        let boundary = operations * numerator / 10;
        let stopped = (0..CANCEL_ATTEMPTS).any(|_| {
            let flag = CancelFlag::new();
            let control = GeometryControl::new(
                flag.clone(),
                Duration::from_secs(10),
                GeometryLimits::default(),
            );
            let (result, lag) = run_then_cancel(
                &control,
                flag,
                |echo| echo.counters().operations >= boundary,
                || {
                    SurfaceIndex::build_controlled(
                        soup(&positions, &indices),
                        glam::DAffine3::IDENTITY,
                        &control,
                    )
                },
            );
            assert!(lag < Duration::from_millis(100));
            let stopped = matches!(
                result,
                BuildOutcome::Partial {
                    value: None,
                    reason: GeometryStop::Cancelled
                }
            );
            assert!(
                stopped || matches!(result, BuildOutcome::Complete(_)),
                "a cancel either stops the build or arrives after it"
            );
            drop(result);
            if stopped {
                assert_eq!(control.counters().memory_bytes, 0);
            }
            stopped
        });
        assert!(stopped, "no cancel landed at {numerator}/10 of the build");
    }
    assert_inner_query_cancelled();
}

fn assert_inner_query_cancelled() {
    use super::super::super::{CancelFlag, GeometryLimits, GeometryStop};
    use super::super::{GeometryControl, QueryOutcome};
    use std::time::Duration;
    let positions = [0., 0., 0., 10., 0., 0., 0., 10., 0.];
    let indices: Vec<u32> = (0..40_000).flat_map(|_| [0, 1, 2]).collect();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let stopped = (0..CANCEL_ATTEMPTS).any(|_| {
        let flag = CancelFlag::new();
        let control = GeometryControl::new(
            flag.clone(),
            Duration::from_secs(10),
            GeometryLimits {
                single_query_tests: u64::MAX,
                ..Default::default()
            },
        );
        let (result, lag) = run_then_cancel(
            &control,
            flag,
            |echo| echo.counters().triangle_tests >= 128,
            || index.nearest_controlled(DVec3::new(2., 2., 1.), 2., &control),
        );
        assert!(lag < Duration::from_millis(100));
        let stopped = matches!(
            result,
            QueryOutcome::Interrupted {
                reason: GeometryStop::Cancelled,
                ..
            }
        );
        assert!(
            stopped || matches!(result, QueryOutcome::Complete(_)),
            "a cancel either stops the query or arrives after it"
        );
        stopped
    });
    assert!(stopped, "no cancel landed inside the query");
}

#[test]
fn overlapping_buckets_reuse_distances_without_changing_exact_hits() {
    use super::super::super::{CancelFlag, GeometryLimits};
    use super::super::{GeometryControl, QueryOutcome};
    let (positions, indices) = plane(6, 1.);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    for lift in [0., 0.5, 2.] {
        let point = DVec3::new(index.cell_size(), index.cell_size(), lift);
        let control = GeometryControl::new(
            CancelFlag::new(),
            std::time::Duration::from_secs(10),
            GeometryLimits {
                triangle_tests: 72,
                single_query_tests: 72,
                ..GeometryLimits::default()
            },
        );
        let actual = index.nearest_controlled(point, 5., &control);
        assert_eq!(
            actual,
            QueryOutcome::Complete(brute_nearest(&index, point, 5.))
        );
        assert!(control.counters().triangle_tests <= 72);
    }
}
#[test]
fn small_index_query_evaluates_each_triangle_at_most_once() {
    use super::super::{GeometryControl, QueryOutcome};
    let positions = [0., 0., 0., 10., 0., 0., 0., 10., 0.];
    let indices: Vec<_> = (0..512).flat_map(|_| [0, 1, 2]).collect();
    let index = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    })
    .unwrap();
    let control = GeometryControl::unlimited();
    let QueryOutcome::Complete(Some(hit)) =
        index.nearest_controlled(DVec3::new(2., 2., 3.), 5., &control)
    else {
        panic!("complete finite query required");
    };
    assert!(hit.point.distance(DVec3::new(2., 2., 0.)) < 1e-12);
    assert_eq!(hit.triangle, 0);
    assert!(
        control.counters().triangle_tests <= 512,
        "bucket visits repeated distance arithmetic: {:?}",
        control.counters()
    );
}

#[test]
fn triangle_bounds_preserve_exact_queries_under_distance_cap() {
    use crate::surface::{CancelFlag, GeometryControl, GeometryLimits, QueryOutcome};
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for triangle in 0..256u32 {
        let x = if triangle == 0 { 0. } else { 20. };
        positions.extend([x, 0., 0., x + 10., 0., 0., x, 10., 0.]);
        indices.extend([triangle * 3, triangle * 3 + 1, triangle * 3 + 2]);
    }
    let index = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    })
    .unwrap();
    let point = DVec3::new(2., 2., 0.1);
    let expected = index.nearest(point, 1.).unwrap();
    let control = GeometryControl::new(
        CancelFlag::new(),
        std::time::Duration::MAX,
        GeometryLimits {
            triangle_tests: 16,
            ..GeometryLimits::default()
        },
    );
    let actual = index.nearest_controlled(point, 1., &control);
    assert_eq!(actual, QueryOutcome::Complete(Some(expected)));
    assert_eq!(expected.triangle, 0);
    assert!(control.counters().triangle_tests <= 16);
}

#[test]
fn coherent_queries_reuse_a_recomputed_facet_bound() {
    use super::super::super::QueryOutcome;
    use super::super::{GeometryControl, SurfaceQueryScratch};
    let (positions, indices) = awkward_mesh();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let point = DVec3::new(18.25, 18.75, 4.);
    let control = GeometryControl::unlimited();
    let mut scratch = SurfaceQueryScratch::new(&control).unwrap();
    let expected = QueryOutcome::Complete(brute_nearest(&index, point, 10.));
    assert_eq!(
        index.nearest_with_scratch(point, 10., &mut scratch),
        expected
    );
    let before = control.counters().operations;
    for _ in 0..100 {
        assert_eq!(
            index.nearest_with_scratch(point, 10., &mut scratch),
            expected
        );
    }
    let warm = control.counters().operations - before;
    let before = control.counters().operations;
    for _ in 0..100 {
        assert_eq!(index.nearest_controlled(point, 10., &control), expected);
    }
    let cold = control.counters().operations - before;
    assert!(warm < cold, "warm {warm}, cold {cold}");
}

#[test]
fn recomputed_hint_is_tested_once_without_losing_source_ties() {
    use super::super::super::QueryOutcome;
    use super::super::{GeometryControl, SurfaceQueryScratch};
    let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let index = SurfaceIndex::build(soup(&positions, &[0, 1, 2])).unwrap();
    let control = GeometryControl::unlimited();
    let mut scratch = SurfaceQueryScratch::new(&control).unwrap();
    for i in 0..16u32 {
        let point = DVec3::new(0.2 + f64::from(i) * 0.01, 0.3, 0.5);
        let before = control.counters().triangle_tests;
        assert_eq!(
            index.nearest_with_scratch(point, 1., &mut scratch),
            QueryOutcome::Complete(brute_nearest(&index, point, 1.))
        );
        assert_eq!(control.counters().triangle_tests - before, 1);
    }
    let duplicate = SurfaceIndex::build(soup(&positions, &[0, 1, 2, 0, 1, 2])).unwrap();
    scratch.hint = Some((1, duplicate.corners[1]));
    let point = DVec3::new(0.2, 0.3, 0.5);
    let expected = brute_nearest(&duplicate, point, 1.).unwrap();
    assert_eq!(expected.triangle, 0);
    assert_eq!(
        duplicate.nearest_with_scratch(point, 1., &mut scratch),
        QueryOutcome::Complete(Some(expected))
    );
    drop(scratch);
    assert_eq!(control.counters().memory_bytes, 0);
}
