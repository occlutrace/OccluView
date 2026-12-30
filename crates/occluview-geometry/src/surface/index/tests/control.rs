//! Tests for geometry control, limits and cancellation.

use std::time::Duration;

use glam::{DAffine3, DVec3};

use super::support::{awkward_mesh, brute_nearest, plane, soup};
use crate::surface::{
    BuildOutcome, CancelFlag, GeometryControl, GeometryLimits, GeometryStop, QueryOutcome,
    SurfaceIndex, SurfaceQueryScratch,
};

#[expect(
    clippy::cast_precision_loss,
    reason = "test sample index and base are small integers"
)]
fn radical_inverse(mut index: usize, base: usize) -> f64 {
    let mut result = 0.0;
    let mut scale = 1.0 / base as f64;
    while index > 0 {
        result += (index % base) as f64 * scale;
        index /= base;
        scale /= base as f64;
    }
    result
}

#[test]
fn controlled_queries_agree_on_ten_thousand_probes() {
    let (positions, indices) = awkward_mesh();
    let mesh = soup(&positions, &indices);
    let unrestricted = SurfaceIndex::build(mesh).unwrap();
    let control = GeometryControl::new(
        CancelFlag::new(),
        Duration::from_secs(10),
        GeometryLimits::default(),
    );
    let BuildOutcome::Complete(index) =
        SurfaceIndex::build_controlled(mesh, DAffine3::IDENTITY, &control)
    else {
        panic!("exact synthetic index");
    };
    for i in 0..10_000usize {
        let point = DVec3::new(
            radical_inverse(i + 1, 2) * 70. - 20.,
            radical_inverse(i + 1, 3) * 70. - 20.,
            radical_inverse(i + 1, 5) * 12. - 6.,
        );
        let radius = 0.1 + radical_inverse(i + 1, 7) * 15.;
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
        Duration::from_secs(10),
        GeometryLimits::default(),
    );
    let mut scratch = SurfaceQueryScratch::new(&control).unwrap();
    for i in 0..10_000usize {
        let selected = if i % 2 == 0 { &index } else { &other };
        let point = DVec3::new(
            radical_inverse(i + 1, 2) * 70. - 20.,
            radical_inverse(i + 1, 3) * 70. - 20.,
            radical_inverse(i + 1, 5) * 12. - 6.,
        );
        let radius = 0.1 + radical_inverse(i + 1, 7) * 15.;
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
                radical_inverse(i + 1, 2) * 40.,
                radical_inverse(i + 1, 3) * 40.,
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
    // Without work ceilings the scratch reports its last queries when it goes.
    drop(scratch);
    assert_eq!(control.counters().query_calls, 10_000);
    let cancel = CancelFlag::new();
    let limited = GeometryControl::new(cancel.clone(), Duration::MAX, GeometryLimits::default());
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
    let (positions, indices) = plane(4, 1.);
    let mut index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let parent = GeometryControl::new(
        CancelFlag::new(),
        Duration::from_secs(10),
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
fn cancelled_query_control_makes_nearest_return_none() {
    let (positions, indices) = plane(4, 1.);
    let mut index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let cancel = CancelFlag::new();
    index.set_query_control(GeometryControl::new(
        cancel.clone(),
        Duration::from_secs(10),
        GeometryLimits::default(),
    ));
    let point = DVec3::new(1.5, 1.5, 1.);
    assert!(index.nearest(point, 2.).is_some());
    cancel.cancel();
    assert!(
        index.nearest(point, 2.).is_none(),
        "a stopped query control must yield no hit, not a best-so-far hit"
    );
}

#[test]
fn per_query_test_cap_does_not_stop_the_shared_control() {
    let positions = [0., 0., 0., 10., 0., 0., 0., 10., 0.];
    let indices: Vec<u32> = (0..4_000).flat_map(|_| [0, 1, 2]).collect();
    let mut index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let control = GeometryControl::new(
        CancelFlag::new(),
        Duration::from_secs(10),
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

#[test]
fn query_local_numerical_stop_does_not_poison_attached_control() {
    let positions = [0., 0., 0., 10., 0., 0., 0., 10., 0.];
    let indices = [0u32, 1, 2];
    let mut index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let control = GeometryControl::new(
        CancelFlag::new(),
        Duration::from_secs(10),
        GeometryLimits::default(),
    );
    index.set_query_control(control.clone());
    let mut scratch = SurfaceQueryScratch::new(&control).unwrap();
    assert!(matches!(
        index.nearest_with_scratch(DVec3::new(2., 2., 1.), 20., &mut scratch),
        QueryOutcome::Complete(Some(_))
    ));
    assert!(matches!(
        index.nearest_with_scratch(DVec3::splat(f64::MAX), f64::MAX, &mut scratch),
        QueryOutcome::Interrupted {
            reason: GeometryStop::Numerical,
            ..
        }
    ));
    assert_eq!(control.checkpoint(), None);
    assert!(matches!(
        index.nearest_with_scratch(DVec3::new(2., 2., 1.), 20., &mut scratch),
        QueryOutcome::Complete(Some(_))
    ));
}

/// An expired deadline yields no hit; a per-query test cap yields the best hit found.
#[test]
fn deadline_and_work_caps_are_honest_in_dense_queries() {
    let positions = [0., 0., 0., 10., 0., 0., 0., 10., 0.];
    let indices: Vec<u32> = (0..20_000).flat_map(|_| [0, 1, 2]).collect();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let control = GeometryControl::new(
        CancelFlag::new(),
        Duration::from_secs(10),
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
    let expired =
        GeometryControl::new(CancelFlag::new(), Duration::ZERO, GeometryLimits::default());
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
    let (positions, indices) = plane(50, 0.5);
    for (memory_bytes, operations, expected) in [
        (4096, 80_000_000, GeometryStop::ResourceLimit),
        (256 * 1024 * 1024, 5000, GeometryStop::WorkLimit),
    ] {
        let control = GeometryControl::new(
            CancelFlag::new(),
            Duration::from_secs(10),
            GeometryLimits {
                operations,
                memory_bytes,
                ..Default::default()
            },
        );
        assert!(matches!(
            SurfaceIndex::build_controlled(
                soup(&positions, &indices),
                DAffine3::IDENTITY,
                &control
            ),
            BuildOutcome::Partial { reason } if reason == expected
        ));
        assert!(control.counters().operations <= operations);
        assert!(control.counters().peak_memory_bytes <= memory_bytes as u64);
        assert_eq!(control.counters().memory_bytes, 0);
    }
}

#[test]
fn cancel_every_stage_of_surface_index() {
    let (positions, indices) = plane(90, 0.4);
    let baseline = GeometryControl::new(
        CancelFlag::new(),
        Duration::from_secs(10),
        GeometryLimits::default(),
    );
    let BuildOutcome::Complete(index) =
        SurfaceIndex::build_controlled(soup(&positions, &indices), DAffine3::IDENTITY, &baseline)
    else {
        panic!("baseline index");
    };
    drop(index);
    let checkpoints = baseline.test_checkpoint_count();
    assert!(checkpoints > 10, "baseline build must visit checkpoints");
    for numerator in [1, 3, 6, 8, 9] {
        let target = checkpoints * numerator / 10;
        let control = GeometryControl::new(
            CancelFlag::new(),
            Duration::from_secs(10),
            GeometryLimits::default(),
        );
        control.test_cancel_at_checkpoint(target);
        let result = SurfaceIndex::build_controlled(
            soup(&positions, &indices),
            DAffine3::IDENTITY,
            &control,
        );
        assert!(
            matches!(
                result,
                BuildOutcome::Partial {
                    reason: GeometryStop::Cancelled
                }
            ),
            "cancel checkpoint {numerator}/10 must stop the build"
        );
        assert_eq!(control.counters().memory_bytes, 0);
    }
    assert_inner_query_cancelled();
}

fn assert_inner_query_cancelled() {
    let positions = [0., 0., 0., 10., 0., 0., 0., 10., 0.];
    let indices: Vec<u32> = (0..40_000).flat_map(|_| [0, 1, 2]).collect();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let baseline = GeometryControl::new(
        CancelFlag::new(),
        Duration::from_secs(10),
        GeometryLimits {
            single_query_tests: u64::MAX,
            ..Default::default()
        },
    );
    let outcome = index.nearest_controlled(DVec3::new(2., 2., 1.), 2., &baseline);
    assert!(matches!(outcome, QueryOutcome::Complete(Some(_))));
    let checkpoints = baseline.test_checkpoint_count();
    assert!(checkpoints > 2, "baseline query must visit checkpoints");
    for numerator in [2, 5, 8] {
        let target = checkpoints * numerator / 10;
        let control = GeometryControl::new(
            CancelFlag::new(),
            Duration::from_secs(10),
            GeometryLimits {
                single_query_tests: u64::MAX,
                ..Default::default()
            },
        );
        control.test_cancel_at_checkpoint(target);
        let result = index.nearest_controlled(DVec3::new(2., 2., 1.), 2., &control);
        assert!(
            matches!(
                result,
                QueryOutcome::Interrupted {
                    reason: GeometryStop::Cancelled,
                    ..
                }
            ),
            "cancel checkpoint {numerator}/10 must stop the query"
        );
    }
}
