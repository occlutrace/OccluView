use super::ThumbnailRendererPool;
use occluview_render::{AdapterPolicy, RenderDeadline};
use std::time::{Duration, Instant};

/// Default timeout for one thumbnail render request.
pub const DEFAULT_THUMBNAIL_TIMEOUT: Duration = Duration::from_millis(6_000);
/// Prewarm setup budget; a real request keeps its own shorter deadline.
const THUMBNAIL_RENDERER_PREWARM_TIMEOUT: Duration = Duration::from_secs(15);
const BACKGROUND_CACHE_WARM_TIMEOUT: Duration = DEFAULT_THUMBNAIL_TIMEOUT;

/// Timing and adapter policy for one request; both deadlines are fixed at construction.
#[derive(Clone, Copy, Debug)]
pub struct ThumbnailRenderRequest {
    response_deadline: Instant,
    cache_warm_deadline: Instant,
    pub(in crate::render_thumb) response_timeout: Duration,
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

    /// Starts a request counting deadlines from `started_at`; the cache warm deadline
    /// is never shorter than [`DEFAULT_THUMBNAIL_TIMEOUT`].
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

/// Warm the shared renderer before the first Explorer request; never call from the COM callback.
pub fn prewarm_thumbnail_renderer() {
    let _ = ThumbnailRendererPool::shared().with_renderer(
        RenderDeadline::after(THUMBNAIL_RENDERER_PREWARM_TIMEOUT),
        crate::offscreen_factory::default_thumbnail_adapter_policy(),
        |_| Ok(()),
    );
}
