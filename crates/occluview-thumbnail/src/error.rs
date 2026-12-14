//! Errors produced by the platform-neutral thumbnail pipeline.

use thiserror::Error;

/// Failures from loading the source mesh or rendering its thumbnail.
#[derive(Debug, Error)]
pub enum ThumbnailError {
    /// Mesh input could not be read or parsed.
    #[error(transparent)]
    Format(#[from] occluview_formats::FormatError),

    /// The renderer could not produce an image.
    #[error(transparent)]
    Render(#[from] occluview_render::RenderError),
}

#[cfg(test)]
mod error_contract {
    use super::*;

    #[test]
    fn every_thumbnail_error_variant_renders_an_operator_message() {
        let variants = [
            ThumbnailError::Format(occluview_formats::FormatError::Unsupported {
                extension: "xyz".to_string(),
            }),
            ThumbnailError::Render(occluview_render::RenderError::NoAdapter),
        ];
        for variant in &variants {
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occluview")
                    && !message.contains("occlu-")
                    && !message.contains("occlu_"),
                "operator message names an internal crate: {message:?}"
            );
        }
    }
}
