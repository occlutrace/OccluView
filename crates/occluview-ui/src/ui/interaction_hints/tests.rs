use super::{
    ALL_SECTIONS, ContextualHint, HintContext, TRACKPAD_SCROLL_GESTURE, contextual_hint_line,
    contextual_line_key,
};
use crate::settings::ScrollBehavior;

const fn contextual_line_english(
    context: HintContext,
    scroll_behavior: ScrollBehavior,
) -> &'static str {
    match context {
        HintContext::Navigation => navigation_line_english(scroll_behavior),
        HintContext::MeshEditing => {
            "LMB select · Shift+click unmark · Drag rectangle · Ctrl+Z undo"
        }
        HintContext::Sculpt => {
            "LMB sculpt · Shift changes mode · Shift+wheel size · Ctrl+wheel force"
        }
        HintContext::Align => "LMB place · Ctrl/Command+drag rotate · Shift+drag erase · RMB undo",
        HintContext::Cut => {
            "LMB plant or move · Ctrl+wheel in Section resizes · F flips · Esc closes"
        }
        HintContext::Measure => "LMB measure · RMB clears · Wheel zooms · Esc closes",
        HintContext::Contacts => {
            "Right-click a layer · Show contacts · drag Red at to repaint · Esc closes"
        }
    }
}

#[cfg(target_os = "macos")]
const fn navigation_line_english(scroll_behavior: ScrollBehavior) -> &'static str {
    macos_navigation_line(scroll_behavior)
}

#[cfg(not(target_os = "macos"))]
const fn navigation_line_english(_: ScrollBehavior) -> &'static str {
    "RMB drag orbit · MMB drag pan · Wheel/pinch zoom · MMB click focus"
}

#[cfg(target_os = "macos")]
const fn macos_navigation_line(scroll_behavior: ScrollBehavior) -> &'static str {
    match scroll_behavior {
        ScrollBehavior::Pan => {
            "RMB drag orbit · MMB drag pan · Trackpad scroll pan · Wheel/pinch zoom · MMB click focus"
        }
        ScrollBehavior::Zoom => {
            "RMB drag orbit · MMB drag pan · Trackpad scroll zoom · Wheel/pinch zoom · MMB click focus"
        }
    }
}

const CONTEXTS_UNDER_TEST: &[HintContext] = &[
    HintContext::Navigation,
    HintContext::MeshEditing,
    HintContext::Sculpt,
    HintContext::Align,
    HintContext::Cut,
    HintContext::Measure,
    HintContext::Contacts,
];

#[test]
fn catalogue_has_every_display_section_with_rows() {
    assert_eq!(ALL_SECTIONS.len(), 8);
    assert!(ALL_SECTIONS.iter().all(|section| !section.rows.is_empty()));
}

#[test]
fn registered_contextual_lines_are_pinned_to_the_catalog() {
    #![allow(
        clippy::expect_used,
        reason = "Hint catalogue tests build the embedded English catalog with expect."
    )]
    let catalog = crate::i18n::catalog::Catalog::build("en").expect("en builds");
    for behavior in [ScrollBehavior::Pan, ScrollBehavior::Zoom] {
        for context in CONTEXTS_UNDER_TEST {
            assert_eq!(
                catalog
                    .text(contextual_line_key(*context, behavior).as_str())
                    .as_deref(),
                Some(contextual_line_english(*context, behavior)),
                "{context:?} hint line drifted from its catalog entry"
            );
        }
    }
}

#[test]
fn navigation_help_matches_trackpad_scroll_support() {
    #![allow(
        clippy::expect_used,
        reason = "Hint catalogue tests build the embedded English catalog with expect."
    )]
    let macos = cfg!(target_os = "macos");
    let navigation = ALL_SECTIONS
        .iter()
        .find(|section| section.key.as_str() == "help-section-navigation")
        .expect("navigation section exists");
    assert_eq!(
        navigation
            .rows
            .iter()
            .any(|row| row.gesture == TRACKPAD_SCROLL_GESTURE),
        macos
    );

    let catalog = crate::i18n::catalog::Catalog::build("en").expect("en builds");
    let behavior = ScrollBehavior::Pan;
    let line = catalog
        .text(contextual_line_key(HintContext::Navigation, behavior).as_str())
        .expect("navigation hint line exists");
    assert_eq!(line.contains("Trackpad scroll pan"), macos);
    assert_eq!(
        contextual_line_english(HintContext::Navigation, behavior).contains("Trackpad scroll pan"),
        macos
    );
}

#[test]
fn hover_line_uses_the_active_locale() {
    struct Fixed(Vec<&'static str>);

    impl crate::i18n::os::OsLocaleSource for Fixed {
        fn preferred_languages(&self) -> Vec<String> {
            self.0.iter().map(|item| (*item).to_owned()).collect()
        }
    }

    let locale = crate::i18n::LocaleManager::startup(None, &Fixed(vec!["de"])).0;
    let hint = ContextualHint {
        context: HintContext::Align,
        scroll_behavior: ScrollBehavior::Pan,
    };
    assert_eq!(
        contextual_hint_line(hint, &locale),
        locale.tr(contextual_line_key(hint.context, hint.scroll_behavior))
    );
    assert_ne!(
        contextual_hint_line(hint, &locale).as_str(),
        contextual_line_english(hint.context, hint.scroll_behavior)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn macos_trackpad_hints_follow_the_selected_scroll_action() {
    #![allow(
        clippy::expect_used,
        reason = "Hint catalogue tests build the embedded English catalog with expect."
    )]
    use super::macos_navigation_line_key;
    use crate::i18n::message_id;

    let catalog = crate::i18n::catalog::Catalog::build("en").expect("en builds");
    let navigation = ALL_SECTIONS
        .iter()
        .find(|section| section.key.as_str() == "help-section-navigation")
        .expect("navigation section exists");
    let trackpad = navigation
        .rows
        .iter()
        .find(|row| row.gesture == TRACKPAD_SCROLL_GESTURE)
        .expect("macOS navigation includes the trackpad row");
    for (behavior, action_key, line_key, line) in [
        (
            ScrollBehavior::Pan,
            message_id!("help-hint-navigation-pan-the-camera"),
            message_id!("help-hintline-navigation-macos-pan"),
            macos_navigation_line(ScrollBehavior::Pan),
        ),
        (
            ScrollBehavior::Zoom,
            message_id!("help-hint-navigation-zoom-toward-the-pointer"),
            message_id!("help-hintline-navigation-macos-zoom"),
            macos_navigation_line(ScrollBehavior::Zoom),
        ),
    ] {
        assert_eq!(trackpad.action_key(behavior), action_key);
        assert_eq!(macos_navigation_line_key(behavior), line_key);
        assert_eq!(catalog.text(line_key.as_str()).as_deref(), Some(line));
        assert_eq!(
            catalog
                .text(trackpad.action_key(behavior).as_str())
                .as_deref(),
            Some(match behavior {
                ScrollBehavior::Pan => "Pan the camera",
                ScrollBehavior::Zoom => "Zoom toward the pointer",
            })
        );
    }
}
