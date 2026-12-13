use super::ThumbnailRendererPool;
use occluview_render::{AdapterPolicy, RenderDeadline};
use std::time::{Duration, Instant};

/// Default maximum wall-clock wait for a shell thumbnail request.
pub const DEFAULT_THUMBNAIL_TIMEOUT: Duration = Duration::from_millis(6_000);
/// Maximum wait for shared renderer setup during prewarm. A real request keeps
/// its own shorter response deadline while it waits for this shared pool slot.
const THUMBNAIL_RENDERER_PREWARM_TIMEOUT: Duration = Duration::from_secs(15);
/// Minimum cache-warm budget for a worker that outlived its response deadline;
/// a request with a longer response timeout keeps that longer budget, and the
/// warmer only writes to the process cache.
const BACKGROUND_CACHE_WARM_TIMEOUT: Duration = DEFAULT_THUMBNAIL_TIMEOUT;

/// Timing and adapter policy for one request.
///
/// Both deadlines are set at entry. A synchronous source read already in
/// progress cannot be interrupted, so a worker that outlives the response may
/// only write to the process cache. The cache-warm deadline is separately
/// bounded from the response deadline.
#[derive(Clone, Copy, Debug)]
pub struct ThumbnailRenderRequest {
    response_deadline: Instant,
    cache_warm_deadline: Instant,
    pub(in crate::render_thumb) response_timeout: Duration,
    adapter_policy: AdapterPolicy,
}

impl ThumbnailRenderRequest {
    /// Create a normal Shell request at the current instant.
    #[must_use]
    pub fn new(timeout: Duration) -> Self {
        Self::from_started_at(
            Instant::now(),
            timeout,
            crate::offscreen_factory::default_thumbnail_adapter_policy(),
        )
    }

    /// Create a request from the instant the Shell call started.
    #[must_use]
    pub fn from_started_at(
        started_at: Instant,
        response_timeout: Duration,
        adapter_policy: AdapterPolicy,
    ) -> Self {
        let cache_warm_timeout = response_timeout.max(BACKGROUND_CACHE_WARM_TIMEOUT);
        Self {
            response_deadline: started_at + response_timeout,
            cache_warm_deadline: started_at + cache_warm_timeout,
            response_timeout,
            adapter_policy,
        }
    }

    /// Absolute cutoff for the COM response.
    #[must_use]
    pub const fn response_deadline(self) -> Instant {
        self.response_deadline
    }

    /// Absolute cutoff for an already-detached cache worker.
    #[must_use]
    pub const fn cache_warm_deadline(self) -> Instant {
        self.cache_warm_deadline
    }

    /// Configured COM-response budget, reported in diagnostics only.
    ///
    /// Timing decisions use [`Self::response_deadline`].
    #[must_use]
    pub const fn response_timeout(self) -> Duration {
        self.response_timeout
    }

    /// Renderer selection policy fixed for this request.
    #[must_use]
    pub const fn adapter_policy(self) -> AdapterPolicy {
        self.adapter_policy
    }
}

/// Create the shared thumbnail renderer ahead of the first Explorer request.
///
/// This is called from a background class-activation warmup, never from the COM
/// rendering callback. The pool serializes this setup with real requests, so
/// no duplicate D3D devices are created under a folder burst.
pub fn prewarm_thumbnail_renderer() {
    let _ = ThumbnailRendererPool::shared().with_renderer(
        RenderDeadline::after(THUMBNAIL_RENDERER_PREWARM_TIMEOUT),
        crate::offscreen_factory::default_thumbnail_adapter_policy(),
        |_| Ok(()),
    );
}
