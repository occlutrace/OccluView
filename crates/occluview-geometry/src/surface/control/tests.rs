use super::{CancelFlag, GeometryControl, GeometryLimits, GeometryStop};

#[test]
fn local_operation_exhaustion_preserves_remaining_global_work() {
    let parent = GeometryControl::new(
        CancelFlag::new(),
        std::time::Duration::from_secs(10),
        GeometryLimits {
            operations: 10,
            ..GeometryLimits::default()
        },
    );
    let local = parent.with_operation_allowance(2);
    let nested = local.with_point_pair_allowance(1);
    assert!(nested.charge_operations(2).is_ok());
    assert_eq!(local.checkpoint(), Some(GeometryStop::WorkLimit));
    assert_eq!(nested.charge_operations(1), Err(GeometryStop::WorkLimit));
    assert_eq!(local.checkpoint(), Some(GeometryStop::WorkLimit));
    assert_eq!(nested.begin_query(), Err(GeometryStop::WorkLimit));
    assert_eq!(
        nested.stop(GeometryStop::WorkLimit),
        GeometryStop::WorkLimit
    );
    assert_eq!(parent.checkpoint(), None);
    assert!(parent.charge_operations(8).is_ok());
    assert_eq!(parent.counters().operations, 10);
    assert_eq!(parent.charge_operations(1), Err(GeometryStop::WorkLimit));
}

#[test]
fn local_point_pair_exhaustion_preserves_global_work() {
    let parent = GeometryControl::new(
        CancelFlag::new(),
        std::time::Duration::from_secs(10),
        GeometryLimits::default(),
    );
    let local = parent.with_point_pair_allowance(2);
    assert!(local.charge_point_pairs(2).is_ok());
    assert_eq!(local.checkpoint(), Some(GeometryStop::WorkLimit));
    assert_eq!(local.charge_point_pairs(1), Err(GeometryStop::WorkLimit));
    assert_eq!(local.checkpoint(), Some(GeometryStop::WorkLimit));
    assert_eq!(parent.checkpoint(), None);
    assert!(parent.charge_point_pairs(1).is_ok());
    assert_eq!(parent.counters().point_pair_tests, 3);
    parent.0.cancel.cancel();
    assert_eq!(local.checkpoint(), Some(GeometryStop::Cancelled));
}

#[test]
fn nested_point_pair_allowance_counts_against_the_parent_budget() {
    let parent = GeometryControl::unlimited();
    let outer = parent.with_point_pair_allowance(2);
    let inner = outer.with_point_pair_allowance(2);
    assert!(inner.charge_point_pairs(2).is_ok());
    assert_eq!(outer.charge_point_pairs(1), Err(GeometryStop::WorkLimit));
    assert_eq!(parent.counters().point_pair_tests, 2);
}

#[test]
fn nested_operation_allowance_is_capped_by_the_enclosing_allowance() {
    let parent = GeometryControl::unlimited();
    let outer = parent.with_operation_allowance(5);
    let inner = outer.with_operation_allowance(10);
    assert!(inner.charge_operations(5).is_ok());
    assert_eq!(inner.charge_operations(1), Err(GeometryStop::WorkLimit));
    assert_eq!(parent.counters().operations, 5);
    assert_eq!(parent.checkpoint(), None);
    assert!(parent.charge_operations(1).is_ok());
}

#[test]
fn parallel_operation_charges_stay_within_the_shared_allowance() {
    for _ in 0..32 {
        let parent = GeometryControl::unlimited();
        let local = parent.with_operation_allowance(10_000);
        let barrier = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    barrier.wait();
                    let _ignored = local.clone().charge_operations(10_000);
                });
            }
        });
        assert!(parent.counters().operations <= 10_000);
    }
}

#[test]
fn refused_point_pair_charge_restores_inner_allowances() {
    let parent = GeometryControl::unlimited();
    let outer = parent.with_point_pair_allowance(5);
    let inner = outer.with_point_pair_allowance(5);
    assert!(outer.charge_point_pairs(1).is_ok());
    assert_eq!(inner.charge_point_pairs(5), Err(GeometryStop::WorkLimit));
    assert!(inner.charge_point_pairs(1).is_ok());
    assert_eq!(parent.counters().point_pair_tests, 2);
}

#[test]
fn cloned_flags_share_cancellation() {
    let flag = CancelFlag::new();
    let echo = flag.clone();
    assert!(!flag.is_cancelled());
    echo.cancel();
    assert!(flag.is_cancelled(), "cancellation reaches every clone");
}

#[test]
fn zero_allowances_are_spent_from_the_start() {
    let parent = GeometryControl::unlimited();
    assert_eq!(
        parent.with_operation_allowance(0).checkpoint(),
        Some(GeometryStop::WorkLimit)
    );
    assert_eq!(
        parent.with_point_pair_allowance(0).checkpoint(),
        Some(GeometryStop::WorkLimit)
    );
    assert_eq!(parent.checkpoint(), None);
}

#[test]
fn global_point_pair_limit_records_the_stop_after_a_local_allowance_is_spent() {
    let parent = GeometryControl::new(
        CancelFlag::new(),
        std::time::Duration::from_secs(10),
        GeometryLimits {
            point_pair_tests: 5,
            ..GeometryLimits::default()
        },
    );
    let local = parent.with_point_pair_allowance(6);
    assert_eq!(local.charge_point_pairs(6), Err(GeometryStop::WorkLimit));
    assert_eq!(parent.checkpoint(), Some(GeometryStop::WorkLimit));
    assert_eq!(local.charge_point_pairs(1), Err(GeometryStop::WorkLimit));
    assert_eq!(parent.counters().point_pair_tests, 0);
}

#[test]
fn audit_geometry_063_3_nested_point_pair_allowance_clamps_to_every_enclosing_allowance() {
    let parent = GeometryControl::unlimited();
    let outer = parent.with_point_pair_allowance(10);
    let middle = outer.with_point_pair_allowance(10);
    assert!(outer.charge_point_pairs(8).is_ok());
    let inner = middle.with_point_pair_allowance(10);
    assert!(inner.charge_point_pairs(2).is_ok());
    assert_eq!(
        inner.checkpoint(),
        Some(GeometryStop::WorkLimit),
        "the enclosing outer allowance had only two tests left at creation"
    );
    assert_eq!(inner.charge_operations(1), Err(GeometryStop::WorkLimit));
}

#[test]
fn expired_control_keeps_refusing_charges() {
    let control = GeometryControl::new(
        CancelFlag::new(),
        std::time::Duration::ZERO,
        GeometryLimits::default(),
    );
    assert_eq!(control.charge_operations(1), Err(GeometryStop::Deadline));
    assert_eq!(
        control.charge_operations(1),
        Err(GeometryStop::Deadline),
        "a control past its deadline must not admit more work"
    );
    assert_eq!(control.counters().operations, 0);
}
