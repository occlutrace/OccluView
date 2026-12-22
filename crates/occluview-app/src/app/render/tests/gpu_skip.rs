//! Which renderer failures let a GPU test skip.

use std::time::Duration;

use occluview_render::{AdapterPolicy, Offscreen, RenderDeadline, RenderError};

/// What initializing the renderer the way the app does it comes to.
pub(super) fn adapter_probe() -> Result<(), RenderError> {
    let policy = AdapterPolicy::HardwareThenFallback;
    pollster::block_on(Offscreen::new_with_adapter_policy(
        policy,
        RenderDeadline::after(Duration::from_secs(60)),
    ))
    .map(drop)
}

/// Only a machine without an adapter may skip.
pub(super) fn require_missing_adapter(probe: &Result<(), RenderError>) {
    match probe {
        Err(RenderError::NoAdapter) => {}
        Err(error) => panic!("the offscreen renderer failed to initialize: {error}"),
        Ok(()) => panic!("an adapter is present, yet the app did not initialize its renderer"),
    }
}

#[test]
fn a_missing_adapter_allows_a_skip() {
    require_missing_adapter(&Err(RenderError::NoAdapter));
}

#[test]
#[should_panic(expected = "failed to initialize")]
fn a_renderer_that_fails_to_initialize_is_not_skipped() {
    require_missing_adapter(&Err(RenderError::Surface("device lost".to_string())));
}

#[test]
#[should_panic(expected = "did not initialize")]
fn a_present_adapter_the_app_did_not_use_is_not_skipped() {
    require_missing_adapter(&Ok(()));
}
