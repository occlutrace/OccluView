//! Wireframe snapshots of the language selector in every embedded locale.

use super::super::*;

/// Width of the wireframe shot screen in points.
const SHOT_SCREEN_WIDTH: f32 = 480.0;
/// Height of the wireframe shot screen in points.
const SHOT_SCREEN_HEIGHT: f32 = 900.0;
/// Height of the simulated toolbar in points.
const SHOT_TOOLBAR_HEIGHT: f32 = 30.0;
/// Rasterized width of the wireframe shot in pixels.
const SHOT_RASTER_WIDTH: u32 = 480;
/// Rasterized height of the wireframe shot in pixels.
const SHOT_RASTER_HEIGHT: u32 = 900;

fn shot_screen() -> egui::Rect {
    egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(SHOT_SCREEN_WIDTH, SHOT_SCREEN_HEIGHT),
    )
}

pub(super) fn settings_frame(
    ctx: &egui::Context,
    locale: &LocaleManager,
    events: Vec<egui::Event>,
) -> anyhow::Result<(egui::FullOutput, egui::Rect)> {
    let mut trigger_rect = None;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(shot_screen()),
            events,
            ..Default::default()
        },
        |ui| {
            egui::Panel::top("settings-language-shot-toolbar")
                .exact_size(SHOT_TOOLBAR_HEIGHT)
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let trigger = show_settings_toolbar_toggle(ui, true, locale, false);
                        trigger_rect = Some(trigger.rect);
                        let _ = settings_popup(
                            &trigger,
                            SettingsPopupInput {
                                settings: &Settings::default(),
                                locale,
                                update_status: &UpdateCheckStatus::Idle,
                                save_error: None,
                                language_save_error: None,
                            },
                        );
                    });
                });
        },
    );
    output.textures_delta.clear();
    Ok((
        output,
        trigger_rect.ok_or_else(|| anyhow::anyhow!("settings toolbar trigger should render"))?,
    ))
}

pub(super) fn click(
    ctx: &egui::Context,
    locale: &LocaleManager,
    position: egui::Pos2,
) -> anyhow::Result<egui::FullOutput> {
    let _ = settings_frame(
        ctx,
        locale,
        vec![
            egui::Event::PointerMoved(position),
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    )?;
    Ok(settings_frame(
        ctx,
        locale,
        vec![
            egui::Event::PointerMoved(position),
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    )?
    .0)
}

fn text_center(output: &egui::FullOutput, text: &str) -> anyhow::Result<egui::Pos2> {
    crate::dev::wireframes::text_center(output, text)
        .ok_or_else(|| anyhow::anyhow!("language selector header should render {text:?}"))
}

#[test]
fn language_selector_wireframes_for_visual_review() -> anyhow::Result<()> {
    use crate::i18n::catalog::EMBEDDED_TAGS;
    use crate::i18n::preference::UiLanguagePreference;

    for tag in EMBEDDED_TAGS {
        let ctx = egui::Context::default();
        ctx.set_visuals(theme::viewer_visuals(ThemePreference::Light));
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let mut manager = LocaleManager::for_tests();
        if *tag != "en" {
            manager.set_preference(UiLanguagePreference::Explicit(tag));
        }

        let (_, trigger) = settings_frame(&ctx, &manager, Vec::new())?;
        let _ = click(&ctx, &manager, trigger.center())?;
        let (visible, _) = settings_frame(&ctx, &manager, Vec::new())?;
        let header = manager.tr(message_id!("settings-language-label"));
        let header_center = text_center(&visible, &header)?;
        crate::dev::wireframes::save_shot_with_texts(
            &format!("settings-language-closed-{tag}"),
            &ctx,
            visible,
            SHOT_RASTER_WIDTH,
            SHOT_RASTER_HEIGHT,
        );

        let _ = click(&ctx, &manager, header_center)?;
        assert!(egui::Popup::is_id_open(&ctx, settings_popup_id()));
        let (open, _) = settings_frame(&ctx, &manager, Vec::new())?;
        assert!(
            text_center(&open, crate::i18n::endonym(tag)).is_ok(),
            "the {tag} language list should render; rendered: {:?}",
            open.shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(text) => Some(text.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
        crate::dev::wireframes::save_shot_with_texts(
            &format!("settings-language-open-{tag}"),
            &ctx,
            open,
            SHOT_RASTER_WIDTH,
            SHOT_RASTER_HEIGHT,
        );
    }
    Ok(())
}
