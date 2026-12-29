use super::*;
use crate::i18n::preference::UiLanguagePreference;

mod language_shots;

#[test]
fn unit_option_labels_follow_the_active_catalog() {
    let mut locale = LocaleManager::for_tests();
    locale.set_preference(UiLanguagePreference::Explicit("ru"));
    assert_eq!(locale.tr(unit_key(UnitDisplay::Millimeters)), "мм");
    assert_eq!(locale.tr(unit_key(UnitDisplay::Inches)), "дюйм");
}

#[test]
fn the_focused_language_header_keeps_its_triangle_in_ink() {
    let ctx = egui::Context::default();
    ctx.set_visuals(theme::viewer_visuals(ThemePreference::Light));
    let locale = LocaleManager::for_tests();
    let mut action = None;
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
        |ui| language::language_section(ui, &locale, &mut action),
    );
    output.textures_delta.clear();

    let ink = theme::ThemeTokens::from_context(&ctx).text();
    let fills: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Path(path) if path.points.len() == 3 => Some(path.fill),
            _ => None,
        })
        .collect();
    assert_eq!(
        fills,
        [ink],
        "the focused header's triangle left the panel ink"
    );
}

#[test]
fn no_tab_stop_in_the_open_settings_is_the_panel_itself() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let locale = LocaleManager::for_tests();
    let (_, trigger) = language_shots::settings_frame(&ctx, &locale, Vec::new())?;
    language_shots::click(&ctx, &locale, trigger.center())?;
    language_shots::settings_frame(&ctx, &locale, Vec::new())?;
    let panel = ctx
        .memory(|memory| memory.area_rect(settings_popup_id()))
        .ok_or_else(|| anyhow::anyhow!("the settings popup should be open"))?;
    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut stops = 0;

    for _ in 0..6 {
        language_shots::settings_frame(&ctx, &locale, vec![tab.clone()])?;
        let stop = ctx
            .memory(egui::Memory::focused)
            .and_then(|id| ctx.read_response(id));
        if let Some(stop) = stop {
            stops += 1;
            assert!(
                stop.rect.height() < panel.height() / 2.0,
                "Tab stopped on the panel surface {:?}",
                stop.rect
            );
        }
    }

    assert!(
        stops >= 4,
        "Tab should reach the controls, saw {stops} stops"
    );
    Ok(())
}

/// Renders the settings popup on `screen` and returns the trigger rect.
fn settings_frame_at(
    ctx: &egui::Context,
    locale: &LocaleManager,
    screen: egui::Rect,
    events: Vec<egui::Event>,
) -> anyhow::Result<egui::Rect> {
    let settings = Settings::default();
    let mut trigger = None;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        },
        |ui| {
            egui::Panel::top("settings-popup-toolbar")
                .exact_size(30.0)
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let response = show_settings_toolbar_toggle(ui, true, locale, false);
                        trigger = Some(response.rect);
                        let _ = settings_popup(
                            &response,
                            SettingsPopupInput {
                                settings: &settings,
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
    trigger.ok_or_else(|| anyhow::anyhow!("the settings toolbar trigger should render"))
}

#[test]
fn tab_focus_stays_inside_the_visible_settings_popup() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let locale = LocaleManager::for_tests();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 384.0));
    let trigger = settings_frame_at(&ctx, &locale, screen, Vec::new())?;
    let pointer = |pressed: bool| {
        vec![
            egui::Event::PointerMoved(trigger.center()),
            egui::Event::PointerButton {
                pos: trigger.center(),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    let _ = settings_frame_at(&ctx, &locale, screen, pointer(true))?;
    let _ = settings_frame_at(&ctx, &locale, screen, pointer(false))?;
    let _ = settings_frame_at(&ctx, &locale, screen, Vec::new())?;
    assert!(
        egui::Popup::is_id_open(&ctx, settings_popup_id()),
        "the settings popup should be open"
    );
    let panel = ctx
        .memory(|memory| memory.area_rect(settings_popup_id()))
        .ok_or_else(|| anyhow::anyhow!("the settings popup should be open"))?;
    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };

    let mut clipped_stops = Vec::new();
    for _ in 0..30 {
        let _ = settings_frame_at(&ctx, &locale, screen, vec![tab.clone()])?;
        // egui scrolls on the following frame and read_response reports the previous pass,
        // so step two frames to observe the settled focus rect.
        let _ = settings_frame_at(&ctx, &locale, screen, Vec::new())?;
        let _ = settings_frame_at(&ctx, &locale, screen, Vec::new())?;
        let stop = ctx
            .memory(egui::Memory::focused)
            .and_then(|id| ctx.read_response(id));
        let Some(stop) = stop else {
            continue;
        };
        let in_popup_column = stop.rect.center().y > panel.top()
            && stop.rect.center().x >= panel.left() - 1.0
            && stop.rect.center().x <= panel.right() + 1.0;
        if in_popup_column && !panel.contains_rect(stop.rect) {
            clipped_stops.push(stop.rect);
        }
    }

    assert!(
        clipped_stops.is_empty(),
        "Tab focused rows the popup draws outside its visible area {panel:?}: {clipped_stops:?}"
    );
    Ok(())
}
