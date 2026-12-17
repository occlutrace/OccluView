use crate::i18n::LocaleManager;
use crate::sculpt::worker::SculptFailure;

#[test]
fn a_terminal_failure_raises_the_error_dialog() {
    let locale = LocaleManager::for_tests();
    let failure = SculptFailure::WorkerStatePoisoned;
    let dialog = super::sculpt_failure_dialog(&locale, &failure);

    assert_eq!(
        dialog.title,
        locale.tr(crate::i18n::message_id!("sculpt-failed-title"))
    );
    let detail = super::describe_sculpt_failure(&locale, &failure);
    assert!(
        dialog.summary.contains(&detail),
        "the summary must carry the typed reason: {}",
        dialog.summary
    );
    assert!(
        dialog.details.contains(&detail),
        "the copyable details must carry the failure for a case record"
    );
}

#[test]
fn failure_details_use_the_localized_title() {
    let locale = LocaleManager::for_tests();
    let dialog = super::sculpt_failure_dialog(&locale, &SculptFailure::WorkerStatePoisoned);
    assert!(
        dialog.details.starts_with(&dialog.title),
        "details must start with the localized title"
    );
    assert!(
        !dialog.details.contains("Sculpt worker stopped"),
        "details must not hard-code an untranslated heading"
    );
}
