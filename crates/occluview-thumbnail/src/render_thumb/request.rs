use std::time::{Duration, Instant};

use occluview_render::{AdapterPolicy, RenderDeadline};

use super::ThumbnailRendererPool;

/// Default timeout for one thumbnail render request.
pub const DEFAULT_THUMBNAIL_TIMEOUT: Duration = Duration::from_millis(6_000);

/// Prewarm setup budget; a real request supplies its own deadline.
const THUMBNAIL_RENDERER_PREWARM_TIMEOUT: Duration = Duration::from_secs(15);

/// Cache-warm budget floor; a shorter response budget still leaves the background render this much time.
const BACKGROUND_CACHE_WARM_TIMEOUT: Duration = DEFAULT_THUMBNAIL_TIMEOUT;

/// Timing and adapter policy for one request; both deadlines are fixed at construction.
#[derive(Clone, Copy, Debug)]
pub struct ThumbnailRenderRequest {
    response_deadline: Instant,
    cache_warm_deadline: Instant,
    response_timeout: Duration,
    adapter_policy: AdapterPolicy,
}

impl ThumbnailRenderRequest {
    /// Starts a request with `timeout` from now and the default adapter policy.
    #[must_use]
    pub fn new(timeout: Duration) -> Self {
        Self::from_started_at(
            Instant::now(),
            timeout,
            crate::offscreen_factory::default_thumbnail_adapter_policy(),
        )
    }

    /// Starts a request counting both deadlines from `started_at`. The cache-warm
    /// budget is the longer of `response_timeout` and [`DEFAULT_THUMBNAIL_TIMEOUT`];
    /// a timeout that overflows the clock expires at `started_at`.
    #[must_use]
    pub fn from_started_at(
        started_at: Instant,
        response_timeout: Duration,
        adapter_policy: AdapterPolicy,
    ) -> Self {
        let cache_warm_timeout = response_timeout.max(BACKGROUND_CACHE_WARM_TIMEOUT);
        Self {
            response_deadline: started_at.checked_add(response_timeout).unwrap_or(started_at),
            cache_warm_deadline: started_at.checked_add(cache_warm_timeout).unwrap_or(started_at),
            response_timeout,
            adapter_policy,
        }
    }

    /// Instant by which the render response must be ready.
    #[must_use]
    pub const fn response_deadline(self) -> Instant {
        self.response_deadline
    }

    /// Instant by which the background cache warm must finish; never earlier than the
    /// response deadline.
    #[must_use]
    pub const fn cache_warm_deadline(self) -> Instant {
        self.cache_warm_deadline
    }

    /// Response budget this request was built with.
    #[must_use]
    pub const fn response_timeout(self) -> Duration {
        self.response_timeout
    }

    /// Adapter selection policy for this request.
    #[must_use]
    pub const fn adapter_policy(self) -> AdapterPolicy {
        self.adapter_policy
    }
}

/// Create and cache the shared offscreen renderer, blocking until it exists or
/// the prewarm budget expires. Call from a worker thread, not the COM callback;
/// a failure is ignored and the next request retries.
pub fn prewarm_thumbnail_renderer() {
    let _ = ThumbnailRendererPool::shared().with_renderer(
        RenderDeadline::after(THUMBNAIL_RENDERER_PREWARM_TIMEOUT),
        crate::offscreen_factory::default_thumbnail_adapter_policy(),
        |_| Ok(()),
    );
}
