use super::lock_recover;
use super::super::{THUMBNAIL_RENDERER_POOL, ThumbnailError};
use crate::offscreen_factory::create_thumbnail_offscreen;
use occluview_render::{AdapterPolicy, Offscreen, RenderDeadline};
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Condvar, Mutex, PoisonError};

#[cfg(test)]
use std::time::Duration;

// Each Offscreen owns a wgpu device, and concurrent D3D device creation makes
// the driver contend.
const MAX_THUMBNAIL_RENDERERS: usize = 1;

pub(in crate::render_thumb) struct ThumbnailRendererPool {
    pub(super) state: Mutex<ThumbnailRendererPoolState>,
    ready: Condvar,
    max_renderers: usize,
    /// Builds a renderer; a function pointer so the failure and panic paths
    /// can be tested without a GPU.
    create_renderer: fn(RenderDeadline, AdapterPolicy) -> Result<Offscreen, ThumbnailError>,
}

#[derive(Default)]
pub(super) struct ThumbnailRendererPoolState {
    pub(super) idle: Vec<Offscreen>,
    pub(super) total_renderers: usize,
}

impl ThumbnailRendererPool {
    pub(in crate::render_thumb) fn shared() -> &'static Self {
        THUMBNAIL_RENDERER_POOL.get_or_init(|| Self::new(default_thumbnail_renderer_pool_size()))
    }

    pub(super) const fn new(max_renderers: usize) -> Self {
        Self::with_create(max_renderers, create_thumbnail_offscreen)
    }

    pub(super) const fn with_create(
        max_renderers: usize,
        create_renderer: fn(RenderDeadline, AdapterPolicy) -> Result<Offscreen, ThumbnailError>,
    ) -> Self {
        Self {
            create_renderer,
            state: Mutex::new(ThumbnailRendererPoolState {
                idle: Vec::new(),
                total_renderers: 0,
            }),
            ready: Condvar::new(),
            max_renderers,
        }
    }

    pub(in crate::render_thumb) fn with_renderer<R>(
        &self,
        deadline: RenderDeadline,
        adapter_policy: AdapterPolicy,
        f: impl FnOnce(&Offscreen) -> Result<R, ThumbnailError>,
    ) -> Result<R, ThumbnailError> {
        let renderer = self.checkout_renderer(deadline, adapter_policy)?;
        let lease = ThumbnailRendererLease::new(self, renderer);
        let Some(offscreen) = lease.offscreen.as_ref() else {
            return Err(ThumbnailError::Render(
                occluview_render::RenderError::Surface(
                    "thumbnail renderer lease lost its Offscreen".to_string(),
                ),
            ));
        };

        // A panic means the render did not finish and the device may be lost
        // or mid-command, so it is discarded rather than returned to the pool.
        match panic::catch_unwind(AssertUnwindSafe(|| f(offscreen))) {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(error)) => {
                // A renderer that reported a GPU/readback error may have a lost
                // device; drop it and release the pool slot instead of reusing it.
                lease.discard();
                Err(error)
            }
            Err(payload) => {
                lease.discard();
                panic::resume_unwind(payload);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn checkout_renderer_within_budget(
        &self,
        budget: Duration,
    ) -> Result<Offscreen, ThumbnailError> {
        self.checkout_renderer(RenderDeadline::after(budget), AdapterPolicy::FallbackOnly)
    }

    pub(super) fn checkout_renderer(
        &self,
        deadline: RenderDeadline,
        adapter_policy: AdapterPolicy,
    ) -> Result<Offscreen, ThumbnailError> {
        loop {
            let mut state = lock_recover(&self.state);
            if let Some(offscreen) = state.idle.pop() {
                return Ok(offscreen);
            }
            if state.total_renderers < self.max_renderers {
                state.total_renderers += 1;
                drop(state);
                // Claim the slot before the device exists so every failure
                // path gives it back; an unwind here would otherwise hold the
                // only renderer forever.
                match panic::catch_unwind(AssertUnwindSafe(|| {
                    (self.create_renderer)(deadline, adapter_policy)
                })) {
                    Ok(Ok(offscreen)) => return Ok(offscreen),
                    Ok(Err(error)) => {
                        self.release_reservation();
                        return Err(error);
                    }
                    Err(payload) => {
                        self.release_reservation();
                        panic::resume_unwind(payload);
                    }
                }
            }
            let remaining = deadline.remaining().map_err(ThumbnailError::Render)?;
            let (_guard, wait) = self
                .ready
                .wait_timeout(state, remaining)
                .unwrap_or_else(PoisonError::into_inner);
            if wait.timed_out() {
                if let Err(error) = deadline.remaining() {
                    return Err(ThumbnailError::Render(error));
                }
            }
        }
    }

    fn release_reservation(&self) {
        let mut state = lock_recover(&self.state);
        state.total_renderers = state.total_renderers.saturating_sub(1);
        drop(state);
        self.ready.notify_one();
    }

    fn return_renderer(&self, offscreen: Offscreen) {
        let mut state = lock_recover(&self.state);
        state.idle.push(offscreen);
        self.ready.notify_one();
    }

    pub(super) fn discard_renderer(&self) {
        let mut state = lock_recover(&self.state);
        state.total_renderers = state.total_renderers.saturating_sub(1);
        self.ready.notify_one();
    }
}

impl Drop for ThumbnailRendererPool {
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.lock() {
            for offscreen in state.idle.drain(..) {
                std::mem::forget(offscreen);
            }
        }
    }
}

pub(super) struct ThumbnailRendererLease<'a> {
    pool: &'a ThumbnailRendererPool,
    pub(super) offscreen: Option<Offscreen>,
}

impl<'a> ThumbnailRendererLease<'a> {
    pub(super) fn new(pool: &'a ThumbnailRendererPool, offscreen: Offscreen) -> Self {
        Self {
            pool,
            offscreen: Some(offscreen),
        }
    }

    fn discard(mut self) {
        let _discarded = self.offscreen.take();
        self.pool.discard_renderer();
    }
}

impl Drop for ThumbnailRendererLease<'_> {
    fn drop(&mut self) {
        if let Some(offscreen) = self.offscreen.take() {
            self.pool.return_renderer(offscreen);
        }
    }
}

pub(super) const fn default_thumbnail_renderer_pool_size() -> usize {
    // GPU device ownership stays separate from the shell's request fan-out;
    // the pool serializes device work while decode jobs prepare in parallel.
    MAX_THUMBNAIL_RENDERERS
}
