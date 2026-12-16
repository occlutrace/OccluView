//! Per-request thumbnail deadlines and adapter policy plus shared renderer prewarming.
//! Deadlines are fixed at construction and cache warming gets at least the 6 second default.

use std::time::{Duration, Instant};

use occluview_render::{AdapterPolicy, RenderDeadline};

use super::concurrency::ThumbnailRendererPool;

/// Default response budget for one thumbnail render request; also the cache-warm floor.
pub const DEFAULT_THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(6);

const THUMBNAIL_RENDERER_PREWARM_TIMEOUT: Duration = Duration::from_secs(15);

const MIN_CACHE_WARM_TIMEOUT: Duration = DEFAULT_THUMBNAIL_TIMEOUT;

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

    /// Starts a request counting both deadlines from `started_at`.
    /// The cache-warm budget is at least [`DEFAULT_THUMBNAIL_TIMEOUT`]; a clock
    /// overflow expires at `started_at`.
    #[must_use]
    pub fn from_started_at(
        started_at: Instant,
        response_timeout: Duration,
        adapter_policy: AdapterPolicy,
    ) -> Self {
        let cache_warm_timeout = response_timeout.max(MIN_CACHE_WARM_TIMEOUT);
        Self {
            response_deadline: started_at
                .checked_add(response_timeout)
                .unwrap_or(started_at),
            cache_warm_deadline: started_at
                .checked_add(cache_warm_timeout)
                .unwrap_or(started_at),
            response_timeout,
            adapter_policy,
        }
    }

    /// Instant by which the render response must be ready.
    #[must_use]
    pub const fn response_deadline(self) -> Instant {
        self.response_deadline
    }

    /// Instant by which the background cache warm must finish.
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
/// the prewarm budget expires; call from a worker thread and ignore failures.
pub fn prewarm_thumbnail_renderer() {
    // Prewarm is best-effort, renderer failures are reported on the first render.
    drop(ThumbnailRendererPool::shared().with_renderer(
        RenderDeadline::after(THUMBNAIL_RENDERER_PREWARM_TIMEOUT),
        crate::offscreen_factory::default_thumbnail_adapter_policy(),
        |_| Ok(()),
    ));
}
