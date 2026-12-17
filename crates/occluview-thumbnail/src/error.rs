//! Thumbnail error type.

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
mod tests;
