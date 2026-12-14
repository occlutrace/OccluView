use super::*;
use crate::app::app_dialogs::{recent_files_popup_id, show_recent_files_popup};
use crate::app::settings::popup::show_settings_toolbar_toggle;
#[cfg(target_os = "macos")]
use crate::app::settings::popup::SettingsAction;
use crate::app::OccluViewApp;
#[cfg(target_os = "macos")]
use crate::app_settings::ScrollBehavior;
use crate::app_settings::Settings;
use crate::desktop::recent_files::RecentFiles;
use crate::desktop::update_notice::UpdateCheckStatus;
use crate::i18n::os::OsLocaleSource;
use crate::i18n::preference::UiLanguagePreference;
use crate::ui::modal_surface::show_information_modal;

struct FixedLocales(&'static [&'static str]);

impl OsLocaleSource for FixedLocales {
    fn preferred_languages(&self) -> Vec<String> {
        self.0.iter().map(|tag| (*tag).to_owned()).collect()
    }
}

fn locale_from_system_languages(tags: &'static [&'static str]) -> crate::i18n::LocaleManager {
    crate::i18n::LocaleManager::startup(None, &FixedLocales(tags)).0
}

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
    let locale = crate::i18n::LocaleManager::for_tests();
    run_toolbar_frame_in(ctx, events, &locale)
}

fn run_toolbar_frame_in(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    locale: &crate::i18n::LocaleManager,
) -> anyhow::Result<ToolbarFrame> {
    run_toolbar_frame_at(ctx, events, locale, standard_screen())
}

/// Runs one frame with default settings.
fn run_toolbar_frame_at(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    locale: &crate::i18n::LocaleManager,
    screen: egui::Rect,
) -> anyhow::Result<ToolbarFrame> {
    run_toolbar_frame_at_with_settings(ctx, events, locale, screen, &Settings::default())
}

fn run_toolbar_frame_at_with_settings(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    locale: &crate::i18n::LocaleManager,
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
    let settings_for_frame = settings.clone();
    let mut recent = RecentFiles::new(1);
    recent.push("case.stl");
    let mut output = ctx.run_ui(input, |ui| {
        egui::Panel::top("settings-test-toolbar")
            .exact_size(30.0)
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let settings = show_settings_toolbar_toggle(ui, true, locale, false);
                    settings_trigger = Some(settings.rect);
                    action = settings_popup(
                        &settings,
                        &settings_for_frame,
                        locale,
                        &UpdateCheckStatus::Idle,
                        None,
                        None,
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
    let _ = run_toolbar_frame(
        ctx,
        vec![
            egui::Event::PointerMoved(position),
            pointer_button(position, true),
        ],
    )?;
    run_toolbar_frame(
        ctx,
        vec![
            egui::Event::PointerMoved(position),
            pointer_button(position, false),
        ],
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
    let locale = crate::i18n::LocaleManager::for_tests();
    run_tall_toolbar_frame_in(ctx, events, &locale)
}

fn run_tall_toolbar_frame_in(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    locale: &crate::i18n::LocaleManager,
) -> anyhow::Result<ToolbarFrame> {
    run_toolbar_frame_at(ctx, events, locale, tall_screen())
}

fn click_tall_screen(ctx: &egui::Context, position: egui::Pos2) -> anyhow::Result<ToolbarFrame> {
    let locale = crate::i18n::LocaleManager::for_tests();
    click_tall_screen_in(ctx, &locale, position)
}

fn click_tall_screen_in(
    ctx: &egui::Context,
    locale: &crate::i18n::LocaleManager,
    position: egui::Pos2,
) -> anyhow::Result<ToolbarFrame> {
    let _ = run_tall_toolbar_frame_in(
        ctx,
        vec![
            egui::Event::PointerMoved(position),
            pointer_button(position, true),
        ],
        locale,
    )?;
    run_tall_toolbar_frame_in(
        ctx,
        vec![
            egui::Event::PointerMoved(position),
            pointer_button(position, false),
        ],
        locale,
    )
}

fn text_center(output: &egui::FullOutput, label: &str) -> anyhow::Result<egui::Pos2> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(text) if text.galley.text() == label => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .ok_or_else(|| anyhow::anyhow!("the production Settings popup should render {label}"))
}

fn text_center_containing(
    output: &egui::FullOutput,
    required_fragments: &[&str],
) -> anyhow::Result<egui::Pos2> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(text)
                if required_fragments
                    .iter()
                    .all(|fragment| text.galley.text().contains(fragment)) =>
            {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .ok_or_else(|| {
            let rendered_text = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(text) => Some(text.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            anyhow::anyhow!(
                "the production Settings popup should render fragments {required_fragments:?}; rendered text: {rendered_text:?}"
            )
        })
}

fn popup_rect(ctx: &egui::Context, id: egui::Id) -> anyhow::Result<egui::Rect> {
    ctx.memory(|memory| memory.area_rect(id))
        .ok_or_else(|| anyhow::anyhow!("the production popup {id:?} should render"))
}

struct ModalFrame {
    should_close: bool,
    backdrop_clicked: bool,
}

fn run_modal_frame(ctx: &egui::Context, events: Vec<egui::Event>) -> ModalFrame {
    let input = egui::RawInput {
        screen_rect: Some(standard_screen()),
        events,
        ..Default::default()
    };
    let mut should_close = false;
    let mut backdrop_clicked = false;
    ctx.run_ui(input, |ui| {
        let response =
            egui::Modal::new(egui::Id::new("about-modal-close-contract")).show(ui.ctx(), |ui| {
                ui.set_min_size(egui::vec2(160.0, 96.0));
            });
        backdrop_clicked = response.backdrop_response.clicked();
        should_close = response.should_close();
    })
    .drop_without_applying_deltas();
    ModalFrame {
        should_close,
        backdrop_clicked,
    }
}

fn responsive_information_modal_frame(
    ctx: &egui::Context,
    screen: egui::Rect,
) -> anyhow::Result<egui::Rect> {
    let id = egui::Id::new("information-modal-resize-contract");
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            show_information_modal(ui.ctx(), id, egui::vec2(560.0, 420.0), "Close", |ui| {
                ui.set_width(304.0_f32.min(ui.available_width()));
                ui.set_min_height(180.0_f32.min(ui.available_height()));
            });
        },
    )
    .drop_without_applying_deltas();
    popup_rect(ctx, id)
}

mod popup;
mod language;
mod modal;
mod screenshot;
