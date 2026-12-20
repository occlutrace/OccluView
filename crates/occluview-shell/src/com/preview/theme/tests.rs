use super::{PreviewTheme, preview_theme_from_apps_use_light_theme};

#[test]
fn a_missing_apps_use_light_theme_value_means_light() {
    assert_eq!(
        preview_theme_from_apps_use_light_theme(Some(true)),
        PreviewTheme::Light
    );
    assert_eq!(
        preview_theme_from_apps_use_light_theme(None),
        PreviewTheme::Light
    );
    assert_eq!(
        preview_theme_from_apps_use_light_theme(Some(false)),
        PreviewTheme::Dark
    );
}

#[test]
#[allow(
    clippy::float_cmp,
    reason = "the background alpha is an exact constant"
)]
fn background_and_canvas_colors_describe_the_same_pane_color() {
    for theme in [PreviewTheme::Light, PreviewTheme::Dark] {
        let background = theme.background_srgb();
        let canvas = theme.canvas_rgba();
        assert_eq!(background[3], 1.0);
        assert_eq!(canvas[3], 255);
        for channel in 0..3 {
            let expected = (background[channel] * 255.0).round();
            assert!(
                (f64::from(canvas[channel]) - expected).abs() <= 0.5,
                "{theme:?} channel {channel} differs between the clear color and the canvas"
            );
        }
    }
}
