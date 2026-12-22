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
