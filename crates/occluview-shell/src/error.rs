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
mod tests {
    use super::*;

    #[test]
    fn every_shell_error_variant_renders_an_operator_message() {
        let variants = [
            ShellError::Format(occluview_formats::FormatError::Unsupported {
                extension: "xyz".to_string(),
            }),
            ShellError::Render(occluview_render::RenderError::NoAdapter),
            ShellError::Platform("the shell call failed".to_string()),
        ];
        for variant in &variants {
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occlu-") && !message.contains("occlu_"),
                "operator message names an internal crate: {message:?}"
            );
        }
    }

    #[test]
    fn platform_message_is_rendered_without_a_win32_prefix() {
        let error = ShellError::Platform("a preview call failed".to_string());
        assert_eq!(error.to_string(), "a preview call failed");
    }

    #[test]
    fn thumbnail_errors_keep_their_format_and_render_classification() {
        let format = ShellError::from(occluview_thumbnail::ThumbnailError::Format(
            occluview_formats::FormatError::Unsupported {
                extension: String::new(),
            },
        ));
        assert!(matches!(format, ShellError::Format(_)));

        let render = ShellError::from(occluview_thumbnail::ThumbnailError::Render(
            occluview_render::RenderError::NoAdapter,
        ));
        assert!(matches!(render, ShellError::Render(_)));
    }
}
