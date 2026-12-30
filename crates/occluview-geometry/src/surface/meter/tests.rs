use std::time::Duration;

use super::{HELD_BACK, WorkMeter};
use crate::surface::{CancelFlag, GeometryControl, GeometryLimits, GeometryStop};

#[test]
fn held_back_work_reaches_the_counters_in_portions_and_on_drop() {
    let control = GeometryControl::unlimited();
    let mut meter = WorkMeter::new(&control);
    meter.begin_query().unwrap();
    let mut tests = 0;
    meter.triangle_test(&mut tests).unwrap();
    assert_eq!(tests, 1);
    assert_eq!(control.counters().operations, 0);
    meter.charge_operations(HELD_BACK).unwrap();
    assert_eq!(control.counters().operations, HELD_BACK);
    meter.charge_operations(3).unwrap();
    drop(meter);
    let counters = control.counters();
    assert_eq!(counters.operations, HELD_BACK + 3);
    assert_eq!((counters.query_calls, counters.triangle_tests), (1, 1));
}

#[test]
fn a_work_ceiling_or_allowance_is_charged_at_once() {
    let limited = GeometryControl::new(
        CancelFlag::new(),
        Duration::MAX,
        GeometryLimits {
            operations: 5,
            ..GeometryControl::unlimited().limits()
        },
    );
    for control in [
        limited,
        GeometryControl::unlimited().with_operation_allowance(5),
    ] {
        let mut meter = WorkMeter::new(&control);
        meter.charge_operations(4).unwrap();
        assert_eq!(control.counters().operations, 4);
        assert_eq!(meter.charge_operations(2), Err(GeometryStop::WorkLimit));
    }
}

#[test]
fn cancellation_is_seen_at_the_next_charge_and_the_deadline_with_a_portion() {
    let cancel = CancelFlag::new();
    let mut meter = WorkMeter::new(&GeometryControl::cancellable(cancel.clone()));
    meter.charge_operations(1).unwrap();
    cancel.cancel();
    assert_eq!(meter.charge_operations(1), Err(GeometryStop::Cancelled));

    let expired = GeometryControl::new(
        CancelFlag::new(),
        Duration::ZERO,
        GeometryControl::unlimited().limits(),
    );
    let mut meter = WorkMeter::new(&expired);
    assert_eq!(
        meter.charge_operations(HELD_BACK),
        Err(GeometryStop::Deadline)
    );
}
