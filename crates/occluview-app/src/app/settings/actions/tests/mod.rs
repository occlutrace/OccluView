//! Settings action tests: shared fixtures and declarations for about, language, popup,
//! and screenshot tests.

use super::*;
use crate::app::OccluViewApp;
use crate::app::recent_popup::{recent_files_popup_id, show_recent_files_popup};
use crate::app::settings::popup::show_settings_toolbar_toggle;
use crate::desktop::recent_files::RecentFiles;
use crate::desktop::update_notice::UpdateCheckStatus;
use crate::i18n::LocaleManager;
use crate::i18n::preference::UiLanguagePreference;
#[cfg(target_os = "macos")]
use crate::settings::ScrollBehavior;
use crate::settings::Settings;

mod about;

mod language;

mod popup;

mod screenshot;

fn standard_screen() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 384.0))
}

struct ToolbarFrame {
    settings_action: Option<SettingsAction>,
    settings_trigger: egui::Rect,
    recent_trigger: egui::Rect,
    output: egui::FullOutput,
}

fn run_toolbar_frame(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> anyhow::Result<ToolbarFrame> {
    let locale = LocaleManager::for_tests();
    run_toolbar_frame_with_locale(ctx, events, &locale)
}

fn run_toolbar_frame_with_locale(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    locale: &LocaleManager,
) -> anyhow::Result<ToolbarFrame> {
    run_toolbar_frame_at(ctx, events, locale, standard_screen())
}

/// Runs one frame with default settings.
fn run_toolbar_frame_at(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    locale: &LocaleManager,
    screen: egui::Rect,
) -> anyhow::Result<ToolbarFrame> {
    run_toolbar_frame_at_with_settings(ctx, events, locale, screen, &Settings::default())
}

fn run_toolbar_frame_at_with_settings(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    locale: &LocaleManager,
    screen: egui::Rect,
    settings: &Settings,
) -> anyhow::Result<ToolbarFrame> {
    let input = egui::RawInput {
        screen_rect: Some(screen),
        safe_area_insets: Some(egui::SafeAreaInsets(egui::Margin::same(4).into())),
        events,
        ..Default::default()
    };
    let mut action = None;
    let mut settings_trigger = None;
    let mut recent_trigger = None;
    let mut recent = RecentFiles::new(1);
    recent.push("case.stl");
    let mut output = ctx.run_ui(input, |ui| {
        egui::Panel::top("settings-test-toolbar")
            .exact_size(30.0)
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let trigger = show_settings_toolbar_toggle(ui, true, locale, false);
                    settings_trigger = Some(trigger.rect);
                    action = settings_popup(
                        &trigger,
                        SettingsPopupInput {
                            settings,
                            locale,
                            update_status: &UpdateCheckStatus::Idle,
                            save_error: None,
                            language_save_error: None,
                        },
                    );

                    let recent_trigger_response =
                        ui.add(egui::Button::new("Recent").min_size(egui::vec2(64.0, 22.0)));
                    recent_trigger = Some(recent_trigger_response.rect);
                    let _ = show_recent_files_popup(&recent_trigger_response, &recent, locale);
                });
            });
    });
    output.textures_delta.clear();
    Ok(ToolbarFrame {
        settings_action: action,
        settings_trigger: settings_trigger
            .ok_or_else(|| anyhow::anyhow!("the toolbar-like Settings trigger should render"))?,
        recent_trigger: recent_trigger
            .ok_or_else(|| anyhow::anyhow!("the toolbar-like Recent trigger should render"))?,
        output,
    })
}

fn run_app_settings_frame(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    screen: egui::Rect,
    app: &mut OccluViewApp,
) -> anyhow::Result<(egui::Rect, egui::FullOutput)> {
    let input = egui::RawInput {
        screen_rect: Some(screen),
        safe_area_insets: Some(egui::SafeAreaInsets(egui::Margin::same(4).into())),
        events,
        ..Default::default()
    };
    let mut trigger = None;
    let mut output = ctx.run_ui(input, |ui| {
        egui::Panel::top("app-settings-test-toolbar")
            .exact_size(30.0)
            .show(ui, |ui| {
                let response = show_settings_toolbar_toggle(ui, true, &app.ui.locale, false);
                trigger = Some(response.rect);
                let Some(mut scene) = app.active_context() else {
                    panic!("live test scene missing");
                };
                scene.show_settings_popup(&response);
            });
        app.apply_workspace_commands(ui.ctx());
    });
    output.textures_delta.clear();
    Ok((
        trigger.ok_or_else(|| anyhow::anyhow!("the app Settings trigger should render"))?,
        output,
    ))
}

fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn click(ctx: &egui::Context, position: egui::Pos2) -> anyhow::Result<ToolbarFrame> {
    click_with_locale(
        ctx,
        &LocaleManager::for_tests(),
        standard_screen(),
        position,
    )
}

fn click_with_locale(
    ctx: &egui::Context,
    locale: &LocaleManager,
    screen: egui::Rect,
    position: egui::Pos2,
) -> anyhow::Result<ToolbarFrame> {
    let _ = run_toolbar_frame_at(
        ctx,
        vec![
            egui::Event::PointerMoved(position),
            pointer_button(position, true),
        ],
        locale,
        screen,
    )?;
    run_toolbar_frame_at(
        ctx,
        vec![
            egui::Event::PointerMoved(position),
            pointer_button(position, false),
        ],
        locale,
        screen,
    )
}

fn click_app_settings(
    ctx: &egui::Context,
    screen: egui::Rect,
    app: &mut OccluViewApp,
    position: egui::Pos2,
) -> anyhow::Result<()> {
    let _ = run_app_settings_frame(
        ctx,
        vec![
            egui::Event::PointerMoved(position),
            pointer_button(position, true),
        ],
        screen,
        app,
    )?;
    let _ = run_app_settings_frame(
        ctx,
        vec![
            egui::Event::PointerMoved(position),
            pointer_button(position, false),
        ],
        screen,
        app,
    )?;
    Ok(())
}

fn tall_screen() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 1_200.0))
}

fn run_tall_toolbar_frame(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> anyhow::Result<ToolbarFrame> {
    let locale = LocaleManager::for_tests();
    run_tall_toolbar_frame_with_locale(ctx, events, &locale)
}

fn run_tall_toolbar_frame_with_locale(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    locale: &LocaleManager,
) -> anyhow::Result<ToolbarFrame> {
    run_toolbar_frame_at(ctx, events, locale, tall_screen())
}

fn click_tall_screen(ctx: &egui::Context, position: egui::Pos2) -> anyhow::Result<ToolbarFrame> {
    click_with_locale(ctx, &LocaleManager::for_tests(), tall_screen(), position)
}

fn click_tall_screen_with_locale(
    ctx: &egui::Context,
    locale: &LocaleManager,
    position: egui::Pos2,
) -> anyhow::Result<ToolbarFrame> {
    click_with_locale(ctx, locale, tall_screen(), position)
}

fn text_center(output: &egui::FullOutput, label: &str) -> anyhow::Result<egui::Pos2> {
    crate::dev::wireframes::text_center(output, label)
        .ok_or_else(|| anyhow::anyhow!("the production Settings popup should render {label}"))
}

fn text_center_containing(
    output: &egui::FullOutput,
    required_fragments: &[&str],
) -> anyhow::Result<egui::Pos2> {
    let texts: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(text) => {
                Some((text.galley.text(), text.visual_bounding_rect().center()))
            }
            _ => None,
        })
        .collect();
    // A folded group's header paints its name and its value as two texts on
    // one line, so a fragment may sit beside the first one instead of in it.
    texts
        .iter()
        .filter(|(text, _)| {
            required_fragments
                .first()
                .is_some_and(|first| text.contains(first))
        })
        .find(|(_, center)| {
            required_fragments.iter().all(|fragment| {
                texts.iter().any(|(other, other_center)| {
                    other.contains(fragment) && (other_center.y - center.y).abs() < SAME_LINE_PX
                })
            })
        })
        .map(|(_, center)| *center)
        .ok_or_else(|| {
            let rendered_text = texts.iter().map(|(text, _)| *text).collect::<Vec<_>>();
            anyhow::anyhow!(
                "the production Settings popup should render fragments {required_fragments:?}; rendered text: {rendered_text:?}"
            )
        })
}

/// Vertical distance within which two texts read as one line, in points.
const SAME_LINE_PX: f32 = 4.0;

fn popup_rect(ctx: &egui::Context, id: egui::Id) -> anyhow::Result<egui::Rect> {
    ctx.memory(|memory| memory.area_rect(id))
        .ok_or_else(|| anyhow::anyhow!("the production popup {id:?} should render"))
}
