use super::*;

/// Writes one popup screenshot per embedded language tag and checks that each tag renders the popup header.
#[test]
fn settings_popup_wireframes_for_visual_review() -> anyhow::Result<()> {
    use crate::i18n::catalog::EMBEDDED_TAGS;
    use crate::i18n::preference::UiLanguagePreference;

    for tag in EMBEDDED_TAGS {
        let ctx = egui::Context::default();
        let mut manager = crate::i18n::LocaleManager::for_tests();
        if *tag != "en" {
            manager.set_preference(UiLanguagePreference::Explicit(tag));
        }
        let initial = run_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;
        let center = initial.settings_trigger.center();
        let _ = click_with_locale(&ctx, &manager, standard_screen(), center)?;
        // Settle popup layout.
        let _ = run_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;
        let frame = run_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;
        let header = manager.tr(crate::i18n::message_id!("settings-header"));
        assert!(
            text_center(&frame.output, &header).is_ok(),
            "the {tag} catalog must render the settings header {header:?}"
        );
        let path = crate::i18n::wireframes::save_shot_with_texts(
            &format!("settings-{tag}"),
            &ctx,
            frame.output,
            500,
            384,
        );
        assert!(path.is_file(), "shot missing: {}", path.display());
    }
    Ok(())
}
