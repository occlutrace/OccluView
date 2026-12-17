use super::{HELP_ROWS, HelpAction, HelpLabel};
use crate::ui::interaction_hints::ALL_SECTIONS;

#[test]
fn help_gesture_rows_resolve_in_the_hint_catalog() {
    for row in HELP_ROWS {
        if let HelpAction::Gesture(gesture) = row.action {
            assert!(
                ALL_SECTIONS
                    .iter()
                    .flat_map(|section| section.rows)
                    .any(|row| row.gesture == gesture),
                "help row {:?} refers to a gesture missing from ALL_SECTIONS",
                row.label
            );
        }
    }
}

#[test]
fn gesture_labels_render_from_the_active_catalog() {
    let locale = crate::i18n::LocaleManager::for_tests_in(&["ru"]);
    assert_eq!(
        locale.tr(crate::i18n::message_id!("help-gesture-mmb-drag")),
        "СКМ перетаскивание"
    );
    assert_eq!(
        locale.tr(crate::i18n::message_id!("help-gesture-wheel-pinch")),
        "Колесо / сведение"
    );
    assert_eq!(
        locale.tr(crate::i18n::message_id!("help-gesture-delete")),
        "Del"
    );
    let german = crate::i18n::LocaleManager::for_tests_in(&["de"]);
    assert_eq!(
        german.tr(crate::i18n::message_id!("help-gesture-delete")),
        "Entf"
    );
    for row in HELP_ROWS {
        if let HelpLabel::Catalog(id) = row.label {
            let label = locale.tr(id);
            assert!(!label.is_empty());
            assert!(!label.contains("drag") && !label.contains("click"));
        }
    }
}
