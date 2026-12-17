//! Test synchronization and environment guards for app tests.

pub(crate) use occluview_tools::test_support::lock_tracing_dispatch;

/// Keep app tests away from the operator's real application state directory.
pub(crate) fn disable_app_state_dir() {
    occluview_tools::desktop::paths::disable();
}
