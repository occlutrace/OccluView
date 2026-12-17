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
