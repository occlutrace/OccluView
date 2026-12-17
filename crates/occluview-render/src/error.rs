//! Render failures shared by the viewport, preview and thumbnail paths.

use std::time::Duration;

use thiserror::Error;

/// GPU surface, readback and adapter failures.
#[derive(Debug, Error)]
pub enum RenderError {
    /// A GPU device, surface or buffer operation failed.
    #[error("wgpu surface error: {0}")]
    Surface(String),

    /// A GPU readback missed its deadline.
    #[error("offscreen GPU readback timed out (requested wait {timeout:?})")]
    ReadbackTimeout {
        /// Requested wait, not elapsed; `ZERO` for an absolute deadline or zero wait.
        timeout: Duration,
    },

    /// No hardware adapter and no software fallback available.
    #[error("no GPU adapter available and software fallback unavailable")]
    NoAdapter,
}

#[cfg(test)]
mod tests;
