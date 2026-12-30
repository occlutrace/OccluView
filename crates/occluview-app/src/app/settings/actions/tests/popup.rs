//! Settings popup tests: render preference redraws and popup interaction.

use super::*;

#[test]
fn render_preferences_redraw_every_scene() -> anyhow::Result<()> {
    for label in ["White", "Ghost cut side"] {
        let ctx = egui::Context::default();
        let screen = tall_screen();
        let mut app = OccluViewApp::new_for_tests(ctx.clone());
        let Some(mut scene) = app.active_context() else {
            panic!("live test scene missing");
        };
        scene.queue_new_scene(crate::app::workspace::commands::SplitSide::Right);
        app.apply_workspace_commands(&ctx);
        for scene in &mut app.workspace.scenes {
            scene.render.invalidation.reset();
        }
        let (trigger, _) = run_app_settings_frame(&ctx, Vec::new(), screen, &mut app)?;
        click_app_settings(&ctx, screen, &mut app, trigger.center())?;
        let (_, visible) = run_app_settings_frame(&ctx, Vec::new(), screen, &mut app)?;
        let control = text_center(&visible, label)?;
        click_app_settings(&ctx, screen, &mut app, control)?;
        if label == "White" {
            assert_eq!(
                app.persistence.settings.viewport_background,
                crate::settings::ViewportBackground::White
            );
        } else {
            assert!(!app.persistence.settings.show_cut_ghost);
        }
        assert!(
            app.workspace
                .scenes
                .iter()
                .all(|scene| scene.render.invalidation.redraw_pending()),
            "{label} must redraw both cached scenes"
        );
    }
    Ok(())
}

#[test]
fn settings_show_no_text_about_the_save_format() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let initial = run_tall_toolbar_frame(&ctx, Vec::new())?;
    let _ = click_tall_screen(&ctx, initial.settings_trigger.center())?;

    let panel = run_tall_toolbar_frame(&ctx, Vec::new())?;
    for removed in [
        "Save format",
        "Its own format",
        "Chosen format",
        "Fallback export format",
        "When saving a scan",
    ] {
        assert!(
            text_center(&panel.output, removed).is_err(),
            "{removed:?} must not appear: the format is decided from the scan"
        );
    }
    let more = text_center(&panel.output, "More")?;
    let _ = click_tall_screen(&ctx, more)?;
    let panel = run_tall_toolbar_frame(&ctx, Vec::new())?;
    assert!(
        text_center(&panel.output, "Remember export folder").is_ok(),
        "the folder-memory row must still render without the format text"
    );
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn macos_settings_offer_a_selectable_smooth_scroll_action() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let locale = LocaleManager::for_tests();
    let settings = Settings::default();
    let run = |events| {
        run_toolbar_frame_at_with_settings(&ctx, events, &locale, tall_screen(), &settings)
    };

    let initial = run(Vec::new())?;
    let trigger = initial.settings_trigger.center();
    let _ = run(vec![
        egui::Event::PointerMoved(trigger),
        pointer_button(trigger, true),
    ])?;
    let _ = run(vec![
        egui::Event::PointerMoved(trigger),
        pointer_button(trigger, false),
    ])?;
    let opened = run(Vec::new())?;
    let navigation = text_center(&opened.output, "Navigation")?;
    let _ = run(vec![
        egui::Event::PointerMoved(navigation),
        pointer_button(navigation, true),
    ])?;
    let _ = run(vec![
        egui::Event::PointerMoved(navigation),
        pointer_button(navigation, false),
    ])?;
    let popup = popup_rect(&ctx, settings_popup_id())?;
    let scroll_position = popup.center();
    // Scroll until the row shows; row heights above it vary.
    let mut visible = run(Vec::new())?;
    for _ in 0..40 {
        if text_center(&visible.output, "Scroll").is_ok() {
            break;
        }
        let _ = run(vec![
            egui::Event::PointerMoved(scroll_position),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -60.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            },
        ])?;
        visible = run(Vec::new())?;
    }
    let rendered_text = visible
        .output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        text_center(&visible.output, "Scroll").is_ok(),
        "Settings did not render the scroll label; visible text: {rendered_text:?}"
    );
    assert!(text_center(&visible.output, "Pan").is_ok());
    let zoom = text_center(&visible.output, "Zoom")?;

    let _ = run(vec![
        egui::Event::PointerMoved(zoom),
        pointer_button(zoom, true),
    ])?;
    let selected = run(vec![
        egui::Event::PointerMoved(zoom),
        pointer_button(zoom, false),
    ])?;
    assert_eq!(
        selected.settings_action,
        Some(SettingsAction::SetScrollBehavior(ScrollBehavior::Zoom))
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn camera_after_saved_scroll(settings: &Settings) -> (bool, occluview_core::Camera) {
    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::pos2(100.0, 80.0), egui::vec2(800.0, 600.0));
    let input = egui::RawInput {
        screen_rect: Some(viewport),
        events: vec![
            egui::Event::PointerMoved(viewport.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 40.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    let mut camera = occluview_core::Camera::default();
    let mut changed = false;
    ctx.run_ui(input, |ui| {
        changed = crate::app::viewport::update_camera_from_scroll(
            &mut camera,
            ui.ctx(),
            viewport,
            settings,
        );
    })
    .drop_without_applying_deltas();
    (changed, camera)
}

#[cfg(target_os = "macos")]
#[test]
fn selected_scroll_action_persists_and_drives_viewport_zoom() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let screen = tall_screen();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    let (trigger, _) = run_app_settings_frame(&ctx, Vec::new(), screen, &mut app)?;
    click_app_settings(&ctx, screen, &mut app, trigger.center())?;

    let (_, opened) = run_app_settings_frame(&ctx, Vec::new(), screen, &mut app)?;
    let navigation = text_center(&opened, "Navigation")?;
    click_app_settings(&ctx, screen, &mut app, navigation)?;
    let popup = popup_rect(&ctx, settings_popup_id())?;
    let (_, mut visible) = run_app_settings_frame(&ctx, Vec::new(), screen, &mut app)?;
    for _ in 0..40 {
        if text_center(&visible, "Zoom").is_ok() {
            break;
        }
        let _ = run_app_settings_frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(popup.center()),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -60.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            screen,
            &mut app,
        )?;
        (_, visible) = run_app_settings_frame(&ctx, Vec::new(), screen, &mut app)?;
    }
    let zoom = text_center(&visible, "Zoom")?;
    click_app_settings(&ctx, screen, &mut app, zoom)?;

    assert_eq!(
        app.persistence.settings.scroll_behavior,
        ScrollBehavior::Zoom
    );
    assert!(
        app.persistence
            .settings_persistence
            .should_attempt(std::time::Instant::now())
    );
    let saved = serde_json::to_vec(&app.persistence.settings)?;
    let loaded: Settings = serde_json::from_slice(&saved)?;
    assert_eq!(loaded.scroll_behavior, ScrollBehavior::Zoom);

    let initial = occluview_core::Camera::default();
    let (changed, zoomed) = camera_after_saved_scroll(&loaded);
    assert!(changed);
    assert_eq!(zoomed.target, initial.target);
    assert!(zoomed.orthographic_height < initial.orthographic_height);
    Ok(())
}

#[cfg(not(target_os = "macos"))]
#[test]
fn non_macos_settings_hide_the_smooth_scroll_action() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let initial = run_toolbar_frame(&ctx, Vec::new())?;
    let _ = click(&ctx, initial.settings_trigger.center())?;
    let visible = run_toolbar_frame(&ctx, Vec::new())?;
    assert!(text_center(&visible.output, "Scroll").is_err());
    Ok(())
}

#[test]
fn settings_toolbar_active_state_follows_popup_memory() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let initial = run_toolbar_frame(&ctx, Vec::new())?;
    assert!(
        (initial.settings_trigger.height() - 22.0).abs() <= 0.01,
        "inactive Settings toolbar height changed"
    );

    let _ = click(&ctx, initial.settings_trigger.center())?;
    assert!(egui::Popup::is_id_open(&ctx, settings_popup_id()));

    let active = run_toolbar_frame(&ctx, Vec::new())?;
    assert!(
        (active.settings_trigger.height() - 26.0).abs() <= 0.01,
        "active Settings toolbar height changed"
    );

    let _ = click(&ctx, active.settings_trigger.center())?;
    assert!(!egui::Popup::is_id_open(&ctx, settings_popup_id()));

    let inactive = run_toolbar_frame(&ctx, Vec::new())?;
    assert!(
        (inactive.settings_trigger.height() - 22.0).abs() <= 0.01,
        "inactive Settings toolbar height changed"
    );
    Ok(())
}

#[test]
fn settings_switches_to_recent_popup() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let initial = run_toolbar_frame(&ctx, Vec::new())?;
    let open_settings = click(&ctx, initial.settings_trigger.center())?;
    assert!(egui::Popup::is_id_open(&ctx, settings_popup_id()));

    let _ = click(&ctx, open_settings.recent_trigger.center())?;

    assert!(!egui::Popup::is_id_open(&ctx, settings_popup_id()));
    assert!(egui::Popup::is_id_open(&ctx, recent_files_popup_id()));
    Ok(())
}

#[test]
fn settings_dismisses_on_outside_click_and_escape() -> anyhow::Result<()> {
    let click_ctx = egui::Context::default();
    let initial = run_toolbar_frame(&click_ctx, Vec::new())?;
    let _ = click(&click_ctx, initial.settings_trigger.center())?;
    let settings = popup_rect(&click_ctx, settings_popup_id())?;
    let outside = egui::pos2(4.0, standard_screen().bottom() - 4.0);
    assert!(!settings.contains(outside));
    let _ = click(&click_ctx, outside)?;
    assert!(!egui::Popup::is_id_open(&click_ctx, settings_popup_id()));

    let escape_ctx = egui::Context::default();
    let initial = run_toolbar_frame(&escape_ctx, Vec::new())?;
    let _ = click(&escape_ctx, initial.settings_trigger.center())?;
    let _ = run_toolbar_frame(
        &escape_ctx,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    )?;
    assert!(!egui::Popup::is_id_open(&escape_ctx, settings_popup_id()));
    Ok(())
}

#[test]
fn settings_fits_safe_content_at_312_points() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let initial = run_toolbar_frame(&ctx, Vec::new())?;
    let _ = click(&ctx, initial.settings_trigger.center())?;
    let _ = run_toolbar_frame(&ctx, Vec::new())?;
    let rect = popup_rect(&ctx, settings_popup_id())?;
    let allowed = ctx.content_rect();
    let expected_content = standard_screen().shrink(4.0);

    assert!(
        (311.0..=313.0).contains(&rect.width()),
        "width was {}",
        rect.width()
    );
    assert_eq!(
        allowed, expected_content,
        "the test harness must expose the safe content rect used for popup placement"
    );
    assert!(
        allowed.contains_rect(rect),
        "popup {rect:?} escaped {allowed:?}"
    );
    Ok(())
}
