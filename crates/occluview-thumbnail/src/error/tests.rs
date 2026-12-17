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
