//! Adapter policy and offscreen renderer construction for thumbnail jobs.
//! Production builds prefer hardware and fall back to software; `cfg(test)` builds use
//! software only, so unit tests do not depend on the host GPU.

use crate::ThumbnailError;
use occluview_render::{AdapterPolicy, Offscreen, RenderDeadline};

/// Production policy: hardware first, software fallback.
pub(crate) const fn shell_adapter_policy() -> AdapterPolicy {
    AdapterPolicy::HardwareThenFallback
}

pub(crate) const fn test_adapter_policy() -> AdapterPolicy {
    AdapterPolicy::FallbackOnly
}

/// The shell policy normally; the fallback-only policy in `cfg(test)` builds.
pub(crate) const fn default_thumbnail_adapter_policy() -> AdapterPolicy {
    if cfg!(test) {
        test_adapter_policy()
    } else {
        shell_adapter_policy()
    }
}

pub(crate) fn create_thumbnail_offscreen(
    deadline: RenderDeadline,
    adapter_policy: AdapterPolicy,
) -> Result<Offscreen, ThumbnailError> {
    pollster::block_on(Offscreen::new_with_adapter_policy(adapter_policy, deadline))
        .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_factory_requests_hardware_then_fallback() {
        assert_eq!(shell_adapter_policy(), AdapterPolicy::HardwareThenFallback);
    }

    #[test]
    fn test_fixture_uses_only_the_fallback_adapter() {
        assert_eq!(test_adapter_policy(), AdapterPolicy::FallbackOnly);
    }
}
