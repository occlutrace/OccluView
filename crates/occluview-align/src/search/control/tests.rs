use super::*;

#[test]
fn cancellation_is_reported_before_the_deadline() {
    let control = SearchControl::new(CancelFlag::new(), Duration::ZERO);
    assert_eq!(
        control.checkpoint(Duration::MAX),
        Some(Completion::Deadline)
    );
    control.cancel();
    assert_eq!(
        control.checkpoint(Duration::MAX),
        Some(Completion::Cancelled)
    );
}

#[test]
fn the_lesser_allowance_decides() {
    let control = SearchControl::new(CancelFlag::new(), Duration::MAX);
    assert_eq!(control.checkpoint(Duration::MAX), None);
    assert_eq!(
        control.checkpoint(Duration::ZERO),
        Some(Completion::Deadline)
    );
}

#[test]
fn surface_admission_uses_the_lesser_wall_limit_and_the_memory_ceiling() {
    let control = SearchControl::new(CancelFlag::new(), Duration::from_secs(3));
    let short = SearchSettings {
        wall_limit: Duration::from_secs(2),
        ..SearchSettings::default()
    };
    let long = SearchSettings {
        wall_limit: Duration::from_secs(5),
        ..SearchSettings::default()
    };
    assert_eq!(
        control.surface_control(&short).wall_limit(),
        Duration::from_secs(2)
    );
    assert_eq!(
        control.surface_control(&long).wall_limit(),
        Duration::from_secs(3)
    );
    let limits = control.surface_control(&short).limits();
    assert_eq!(limits.memory_bytes, SURFACE_MEMORY_BYTES);
    assert_eq!(limits.query_calls, u64::MAX);
    assert_eq!(limits.triangle_tests, u64::MAX);
    assert_eq!(limits.single_query_tests, u64::MAX);
    assert_eq!(limits.operations, u64::MAX);
    assert_eq!(limits.point_pair_tests, u64::MAX);
    assert_eq!(limits.input_triangles, usize::MAX);
    assert_eq!(limits.input_vertices, usize::MAX);
}
