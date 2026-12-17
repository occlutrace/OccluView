//! Shell extension error type.

use thiserror::Error;

/// Errors raised by the shell extension.
#[derive(Debug, Error)]
pub enum ShellError {
    /// Failure detected while reading or parsing a mesh file format.
    #[error(transparent)]
    Format(#[from] occluview_formats::FormatError),

    /// GPU surface, readback, or adapter failure.
    #[error(transparent)]
    Render(#[from] occluview_render::RenderError),

    /// Win32, file, or preview-state failure carrying an operator message.
    #[error("{0}")]
    Platform(String),
}

impl From<occluview_thumbnail::ThumbnailError> for ShellError {
    fn from(error: occluview_thumbnail::ThumbnailError) -> Self {
        match error {
            occluview_thumbnail::ThumbnailError::Format(error) => Self::Format(error),
            occluview_thumbnail::ThumbnailError::Render(error) => Self::Render(error),
        }
    }
}

#[cfg(test)]
mod tests;
