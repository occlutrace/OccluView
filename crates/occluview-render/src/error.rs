//! Render failures shared by the viewport, preview and thumbnail paths.

use std::time::Duration;
use thiserror::Error;

/// GPU surface, readback, and adapter failures.
#[derive(Debug, Error)]
pub enum RenderError {
    /// Surface creation or configuration failed; carries a human-readable message.
    #[error("wgpu surface error: {0}")]
    Surface(String),

    /// A GPU readback did not finish before its deadline; retryable under load.
    #[error("offscreen GPU readback timed out after {timeout:?}")]
    ReadbackTimeout {
        /// The requested wait, not elapsed time; `ZERO` means already passed.
        timeout: Duration,
    },

    /// Neither a hardware adapter nor the software fallback is available.
    #[error("no GPU adapter available and software fallback unavailable")]
    NoAdapter,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variant_name(error: &RenderError) -> &'static str {
        match error {
            RenderError::Surface(_) => "Surface",
            RenderError::ReadbackTimeout { .. } => "ReadbackTimeout",
            RenderError::NoAdapter => "NoAdapter",
        }
    }

    #[test]
    fn every_render_error_variant_renders_an_operator_message() {
        let variants = [
            RenderError::Surface("the surface was lost".to_string()),
            RenderError::ReadbackTimeout {
                timeout: Duration::from_secs(5),
            },
            RenderError::NoAdapter,
        ];
        for variant in &variants {
            assert!(!variant_name(variant).is_empty());
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occlu-") && !message.contains("occlu_"),
                "operator message names an internal crate: {message:?}"
            );
        }
    }
}
