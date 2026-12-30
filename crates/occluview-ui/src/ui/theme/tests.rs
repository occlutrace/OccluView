use egui::widget_style::{Classes, HasClasses as _, SELECTED_CLASS, WidgetState};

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

/// WCAG relative luminance of an opaque sRGB color.
fn luminance(color: egui::Color32) -> f32 {
    let channel = |value: u8| {
        let c = f32::from(value) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

fn contrast(first: egui::Color32, second: egui::Color32) -> f32 {
    let (a, b) = (luminance(first), luminance(second));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn a_focused_or_pressed_widget_keeps_its_label_readable() {
    for theme in [ThemePreference::Light, ThemePreference::Dark] {
        let visuals = viewer_visuals(theme);
        let tokens = ThemeTokens::from_preference(theme);
        let ink = visuals.override_text_color.unwrap_or(tokens.text());
        // The fill is premultiplied, so it lies over the panel as egui blends it.
        let fill = tokens
            .panel_fill()
            .blend(visuals.widgets.active.weak_bg_fill);

        let ratio = contrast(ink, fill);

        assert!(
            ratio >= 4.5,
            "{theme:?}: label contrast {ratio} on a focused widget"
        );
    }
}

/// The shapes of one frame in which `add` is run and Tab moves focus to its first widget.
fn tab_into(add: impl Fn(&mut egui::Ui)) -> (egui::Context, Vec<egui::epaint::ClippedShape>) {
    let ctx = egui::Context::default();
    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut output = ctx.run_ui(
        egui::RawInput {
            focused: true,
            events: vec![tab],
            ..Default::default()
        },
        |ui| add(ui),
    );
    output.textures_delta.clear();
    (ctx, output.shapes)
}

fn has_ring(shapes: &[egui::epaint::ClippedShape], ink: egui::Color32) -> bool {
    shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Rect(rect) => {
            rect.stroke.color == ink
                && (rect.stroke.width - metrics::FOCUS_STROKE_PX).abs() <= 0.01
                && rect.fill == egui::Color32::TRANSPARENT
        }
        _ => false,
    })
}

#[test]
fn a_focused_primary_button_shows_a_ring_on_its_fill() {
    let (ctx, shapes) = tab_into(|ui| {
        let tokens = ThemeTokens::from_ui(ui);
        ui.add(primary_button(tokens, "Save"));
    });

    let tokens = ThemeTokens::from_context(&ctx);
    assert!(
        has_ring(&shapes, tokens.on_accent()),
        "no ring on the accent fill"
    );
}

#[test]
fn a_focused_button_with_its_own_look_shows_a_ring_around_it() {
    let (ctx, shapes) = tab_into(|ui| {
        ui.add(RingedButton::around(
            egui::Button::new("Close").frame(false),
        ));
    });

    let accent = ThemeTokens::from_context(&ctx).accent();
    assert!(
        has_ring(&shapes, accent),
        "a frameless button shows no focus"
    );
}

#[test]
fn every_tab_stop_in_a_window_title_bar_is_ringed() {
    let ctx = egui::Context::default();
    let mut open = true;
    let mut title_stops = std::collections::HashSet::new();
    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };

    // Two frames lay the window out, then Tab walks the drag strip, the close button and the body.
    for step in 0..8 {
        let mut shown = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                focused: true,
                events: if step < 2 { vec![] } else { vec![tab.clone()] },
                ..Default::default()
            },
            |ui| {
                let tokens = ThemeTokens::from_ui(ui);
                let response = window(tokens, "Tool", 200.0)
                    .open(&mut open)
                    .show(ui.ctx(), |ui| {
                        ui.button("OK").clicked();
                    });
                if let Some(response) = response {
                    ring_window_title(ui.ctx(), &response.response);
                    shown = Some(response.response.rect);
                }
            },
        );
        output.textures_delta.clear();

        let stop = ctx
            .memory(egui::Memory::focused)
            .and_then(|id| ctx.read_response(id));
        let (Some(stop), Some(window_rect)) = (stop, shown) else {
            continue;
        };
        if stop.rect.center().y < window_rect.top() + metrics::WINDOW_TITLE_BAND_PX {
            title_stops.insert(stop.id);
            let accent = ThemeTokens::from_context(&ctx).accent();
            assert!(
                has_ring(&output.shapes, accent),
                "a title bar stop at {:?} shows no focus",
                stop.rect
            );
        }
    }

    assert_eq!(title_stops.len(), 2, "the drag strip and the close button");
}

/// A selected button paints its label in the selection ink over the selection fill; egui
/// reads both from `Visuals::selection` (see `Style::button_style`), not from the theme ink.
#[test]
fn selected_button_label_keeps_contrast() {
    let classes = Classes::default().with_class(SELECTED_CLASS);
    for theme in [ThemePreference::Light, ThemePreference::Dark] {
        let tokens = ThemeTokens::from_preference(theme);
        let style = egui::Style {
            visuals: viewer_visuals(theme),
            ..Default::default()
        };
        let selected = style.button_style(&classes, WidgetState::Inactive);
        let ink = selected.text_style.color;
        let fill = tokens.panel_fill().blend(selected.frame.fill);

        let ratio = contrast(ink, fill);

        assert!(
            ratio >= 4.5,
            "{theme:?}: selected button label contrast {ratio} is below WCAG AA 4.5"
        );
    }
}

#[test]
fn warning_ink_meets_contrast_on_panels() {
    for theme in [ThemePreference::Light, ThemePreference::Dark] {
        let tokens = ThemeTokens::from_preference(theme);
        let ratio = contrast(tokens.warning(), tokens.panel_fill());

        assert!(
            ratio >= 4.5,
            "{theme:?}: warning ink contrast {ratio} is below WCAG AA 4.5"
        );
    }
}
