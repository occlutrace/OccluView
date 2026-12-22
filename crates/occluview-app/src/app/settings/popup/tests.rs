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
