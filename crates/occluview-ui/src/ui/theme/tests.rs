use super::*;

#[test]
fn overlay_frame_keeps_the_established_panel_geometry() {
    let ctx = egui::Context::default();
    let frame = overlay_frame(ThemeTokens::from_context(&ctx));

    assert_eq!(frame.corner_radius, egui::CornerRadius::same(10));
    assert_eq!(frame.inner_margin, egui::Margin::symmetric(10, 8));
    assert_eq!(frame.shadow.offset, [0, 4]);
    assert_eq!(frame.shadow.blur, 16);
    assert_eq!(frame.shadow.spread, 0);
    assert!((frame.stroke.width - 1.0).abs() < f32::EPSILON);
    assert_eq!(
        frame.stroke.color,
        ThemeTokens::from_context(&ctx).panel_stroke()
    );
}

#[test]
fn tokens_follow_their_own_context_when_themes_are_interleaved() {
    let light = egui::Context::default();
    let dark = egui::Context::default();
    light.set_visuals(egui::Visuals::light());
    dark.set_visuals(egui::Visuals::dark());

    let light_text = ThemeTokens::from_context(&light).text();
    let light_fill = ThemeTokens::from_context(&light).panel_fill();
    let dark_text = ThemeTokens::from_context(&dark).text();
    let dark_fill = ThemeTokens::from_context(&dark).panel_fill();

    assert_ne!(light_text, dark_text);
    assert_ne!(light_fill, dark_fill);
    assert_eq!(ThemeTokens::from_context(&light).text(), light_text);
    assert_eq!(ThemeTokens::from_context(&dark).panel_fill(), dark_fill);
}

#[test]
fn viewer_visuals_keep_the_established_corner_and_shadow_geometry() {
    let visuals = viewer_visuals(ThemePreference::Light);

    assert_eq!(visuals.window_corner_radius, egui::CornerRadius::same(10));
    assert_eq!(visuals.menu_corner_radius, egui::CornerRadius::same(8));
    assert_eq!(visuals.popup_shadow.offset, [0, 3]);
    assert_eq!(visuals.popup_shadow.blur, 12);
    assert_eq!(visuals.popup_shadow.spread, 0);
    for widget in [
        visuals.widgets.inactive,
        visuals.widgets.hovered,
        visuals.widgets.active,
    ] {
        assert_eq!(widget.corner_radius, egui::CornerRadius::same(4));
    }
}

#[test]
fn dark_theme_keeps_the_same_geometry_with_dark_surfaces() {
    let visuals = viewer_visuals(ThemePreference::Dark);

    assert_eq!(visuals.window_corner_radius, egui::CornerRadius::same(10));
    assert_eq!(visuals.popup_shadow.blur, 12);
    assert_ne!(
        visuals.widgets.inactive.weak_bg_fill,
        egui::Color32::from_rgb(236, 239, 243),
        "dark theme must not keep the light resting fill"
    );
}
