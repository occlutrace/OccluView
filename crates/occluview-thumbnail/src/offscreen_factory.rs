//! Adapter policy and offscreen renderer construction for thumbnail jobs.

use occluview_render::{AdapterPolicy, Offscreen, RenderDeadline};

use crate::ThumbnailError;

const fn production_adapter_policy() -> AdapterPolicy {
    AdapterPolicy::HardwareThenFallback
}

const fn test_adapter_policy() -> AdapterPolicy {
    AdapterPolicy::FallbackOnly
}

pub(crate) const fn default_thumbnail_adapter_policy() -> AdapterPolicy {
    if cfg!(test) {
        test_adapter_policy()
    } else {
        production_adapter_policy()
    }
}

pub(crate) fn create_thumbnail_offscreen(
    deadline: RenderDeadline,
    adapter_policy: AdapterPolicy,
) -> Result<Offscreen, ThumbnailError> {
    pollster::block_on(Offscreen::new_with_adapter_policy(adapter_policy, deadline))
        .map_err(Into::into)
}
