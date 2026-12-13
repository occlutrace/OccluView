use super::*;

/// Writes one popup screenshot per embedded language tag.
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
        let initial = run_toolbar_frame_in(&ctx, Vec::new(), &manager)?;
        let center = initial.settings_trigger.center();
        let press = |position| {
            run_toolbar_frame_in(
                &ctx,
                vec![
                    egui::Event::PointerMoved(position),
                    pointer_button(position, true),
                ],
                &manager,
            )
        };
        let release = |position| {
            run_toolbar_frame_in(
                &ctx,
                vec![
                    egui::Event::PointerMoved(position),
                    pointer_button(position, false),
                ],
                &manager,
            )
        };
        let _ = press(center)?;
        let _ = release(center)?;
        // Settle popup layout.
        let _ = run_toolbar_frame_in(&ctx, Vec::new(), &manager)?;
        let frame = run_toolbar_frame_in(&ctx, Vec::new(), &manager)?;
        let path = crate::i18n::shots::save_shot_with_texts(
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
