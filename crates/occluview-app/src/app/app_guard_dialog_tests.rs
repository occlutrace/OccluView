//! Unsaved-work guard sizing test.

use anyhow::Context as _;

use super::guard_dialog::{show_guard_dialog, GuardDialogSpec};
use super::*;

#[test]
fn production_guard_dialog_stays_content_sized() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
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
    assert!(rect.width() <= 460.0, "guard width was {}", rect.width());
    assert!(rect.height() <= 150.0, "guard height was {}", rect.height());
    Ok(())
}
