use eframe::egui;

use super::{GuardDialogSpec, show_guard_dialog};

/// Width of the test screen in points.
const TEST_SCREEN_WIDTH: f32 = 800.0;
/// Height of the test screen in points.
const TEST_SCREEN_HEIGHT: f32 = 600.0;
/// Maximum allowed guard dialog width in points.
const MAX_GUARD_WIDTH: f32 = 460.0;
/// Maximum allowed guard dialog height in points.
const MAX_GUARD_HEIGHT: f32 = 150.0;

#[test]
fn production_guard_dialog_stays_content_sized() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(TEST_SCREEN_WIDTH, TEST_SCREEN_HEIGHT),
        )),
        ..Default::default()
    };
    ctx.run_ui(input, |ui| {
        let locale = crate::i18n::LocaleManager::for_tests();
        let _ = show_guard_dialog(
            ui.ctx(),
            &locale,
            GuardDialogSpec {
                id: "guard-size-contract",
                title: "Unsaved mesh edits",
                headline: "Edited layers have not been saved to disk.",
                note: Some("3 edited layers are affected."),
                detail: "Save exports each edited layer and then closes.",
                destructive_label: "Close without saving",
            },
        );
    })
    .drop_without_applying_deltas();

    let Some(rect) = ctx.memory(|memory| memory.area_rect(egui::Id::new("guard-size-contract")))
    else {
        return Err(anyhow::anyhow!("the production guard should render"));
    };
    assert!(
        rect.width() <= MAX_GUARD_WIDTH,
        "guard width was {}",
        rect.width()
    );
    assert!(
        rect.height() <= MAX_GUARD_HEIGHT,
        "guard height was {}",
        rect.height()
    );
    Ok(())
}
