//! Operator-facing controls catalog and the contextual hint line. Gesture
//! strings document input; they do not route it.

use crate::i18n::{LocaleManager, MessageId, message_id};
use crate::settings::ScrollBehavior;
use crate::ui::theme::metrics;

/// One help row: a gesture lookup key and the catalog key for its action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HintRow {
    /// Gesture text shown in the help row.
    pub gesture: &'static str,
    /// Catalog key rendering the localized action.
    key: MessageId,
}

impl HintRow {
    /// Catalog key for this row, resolving the trackpad scroll row from `scroll_behavior`.
    pub fn action_key(self, scroll_behavior: ScrollBehavior) -> MessageId {
        if self.gesture == TRACKPAD_SCROLL_GESTURE {
            trackpad_scroll_action_key(scroll_behavior)
        } else {
            self.key
        }
    }
}

/// One help section: title key and its gesture rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HintSection {
    /// Catalog key rendering the section title.
    pub key: MessageId,
    /// Gesture rows shown under the section title.
    pub rows: &'static [HintRow],
}

/// Interaction mode selecting the contextual hint line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HintContext {
    /// Camera navigation and workspace gestures.
    Navigation,
    /// Face selection and mesh edit commands.
    MeshEditing,
    /// Sculpt tool gestures.
    Sculpt,
    /// Alignment and measurement gestures.
    Align,
    /// Cut view disc placement and resizing.
    Cut,
    /// Ruler measurement gestures.
    Measure,
    /// Occlusal contact reading gestures.
    Contacts,
}

/// Hint context and current scroll behavior for the status line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ContextualHint {
    /// Active interaction mode for the hint line.
    pub context: HintContext,
    /// Current trackpad scroll behavior.
    pub scroll_behavior: ScrollBehavior,
}

const TRACKPAD_SCROLL_GESTURE: &str = "Two-finger scroll";

const NAVIGATION: &[HintRow] = &[
    HintRow {
        gesture: "RMB drag",
        key: message_id!("help-hint-navigation-orbit-the-camera"),
    },
    HintRow {
        gesture: "MMB drag",
        key: message_id!("help-hint-navigation-pan-the-camera"),
    },
    #[cfg(target_os = "macos")]
    HintRow {
        gesture: TRACKPAD_SCROLL_GESTURE,
        key: message_id!("help-hint-navigation-pan-the-camera"),
    },
    HintRow {
        gesture: "LMB + RMB drag",
        key: message_id!("help-hint-navigation-pan-the-camera-2"),
    },
    HintRow {
        gesture: "Wheel",
        key: message_id!("help-hint-navigation-zoom-toward-the-pointer"),
    },
    HintRow {
        gesture: "Pinch",
        key: message_id!("help-hint-navigation-zoom-toward-the-pointer"),
    },
    HintRow {
        gesture: "MMB click",
        key: message_id!("help-hint-navigation-recenter-on-the-surface"),
    },
    HintRow {
        gesture: "Double-click",
        key: message_id!("help-hint-navigation-recenter-on-the-surface-when-enabled"),
    },
    HintRow {
        gesture: "RMB click",
        key: message_id!("help-hint-navigation-open-the-layer-or-scene-menu-when-stationary"),
    },
];

const TOOLS: &[HintRow] = &[
    HintRow {
        gesture: "F6 / Shift+F6",
        key: message_id!("help-workspace-switch"),
    },
    HintRow {
        gesture: "Layers: drag",
        key: message_id!("help-workspace-drag"),
    },
    HintRow {
        gesture: "Divider: ← / → / Home",
        key: message_id!("help-workspace-divider"),
    },
    HintRow {
        gesture: "Ctrl+O",
        key: message_id!("help-hint-tools-open-a-file"),
    },
    HintRow {
        gesture: "C",
        key: message_id!("help-hint-tools-open-cut-view"),
    },
    HintRow {
        gesture: "M",
        key: message_id!("help-hint-tools-arm-the-ruler"),
    },
    HintRow {
        gesture: "T",
        key: message_id!("help-hint-tools-arm-thickness"),
    },
    HintRow {
        gesture: "A",
        key: message_id!("help-hint-tools-open-align"),
    },
    HintRow {
        gesture: "E",
        key: message_id!("help-hint-tools-open-mesh-editing"),
    },
];

const MESH_EDITING: &[HintRow] = &[
    HintRow {
        gesture: "LMB click",
        key: message_id!("help-hint-mesh-editing-select-a-face"),
    },
    HintRow {
        gesture: "Shift+click",
        key: message_id!("help-hint-mesh-editing-unmark-a-face-or-screen-selection"),
    },
    HintRow {
        gesture: "Rectangle drag",
        key: message_id!("help-hint-mesh-editing-select-faces-in-a-screen-rectangle"),
    },
    HintRow {
        gesture: "Lasso points",
        key: message_id!("help-hint-mesh-editing-draw-a-freehand-selection-outline"),
    },
    HintRow {
        gesture: "Enter / double-click",
        key: message_id!("help-hint-mesh-editing-close-and-apply-a-lasso-outline"),
    },
    HintRow {
        gesture: "Esc",
        key: message_id!("help-hint-mesh-editing-cancel-the-active-lasso-outline"),
    },
    HintRow {
        gesture: "Ctrl+A",
        key: message_id!("help-hint-mesh-editing-select-all-visible-faces"),
    },
    HintRow {
        gesture: "Delete / Backspace",
        key: message_id!("help-hint-mesh-editing-delete-selected-faces"),
    },
    HintRow {
        gesture: "Ctrl+Z",
        key: message_id!("help-hint-mesh-editing-undo-the-last-mesh-edit"),
    },
    HintRow {
        gesture: "Ctrl+Y / Ctrl+Shift+Z",
        key: message_id!("help-hint-mesh-editing-redo-the-last-mesh-edit"),
    },
];

const SCULPT: &[HintRow] = &[
    HintRow {
        gesture: "1",
        key: message_id!("help-hint-sculpt-choose-add-remove"),
    },
    HintRow {
        gesture: "2",
        key: message_id!("help-hint-sculpt-choose-smooth"),
    },
    HintRow {
        gesture: "LMB drag",
        key: message_id!("help-hint-sculpt-sculpt-under-the-brush"),
    },
    HintRow {
        gesture: "Shift + LMB drag",
        key: message_id!("help-hint-sculpt-remove-or-strengthen-the-active-brush-mode"),
    },
    HintRow {
        gesture: "Ctrl/⌘+Shift + LMB drag",
        key: message_id!("help-hint-sculpt-gentle-relax"),
    },
    HintRow {
        gesture: "Shift+wheel",
        key: message_id!("help-hint-sculpt-change-brush-size"),
    },
    HintRow {
        gesture: "Ctrl+wheel",
        key: message_id!("help-hint-sculpt-change-brush-intensity"),
    },
];

const ALIGN_AND_MEASURE: &[HintRow] = &[
    HintRow {
        gesture: "LMB click",
        key: message_id!("help-hint-align-measure-place-an-alignment-point-or-measurement-point"),
    },
    HintRow {
        gesture: "LMB click on a ruler line",
        key: message_id!("help-hint-align-measure-end-a-ruler-on-a-ruler-line"),
    },
    HintRow {
        gesture: "Shift in Ruler",
        key: message_id!("help-hint-align-measure-switch-between-any-angle-and-90"),
    },
    HintRow {
        gesture: "Ctrl/Command + LMB drag",
        key: message_id!("help-hint-align-measure-rotate-a-scan-in-align-s-manual-mode"),
    },
    HintRow {
        gesture: "Shift + LMB drag",
        key: message_id!("help-hint-align-measure-erase-an-align-exclusion-region"),
    },
    HintRow {
        gesture: "Shift+wheel",
        key: message_id!("help-hint-align-measure-change-align-exclusion-brush-size"),
    },
    HintRow {
        gesture: "RMB click",
        key: message_id!("help-hint-align-measure-undo-the-last-alignment-point-when-stationary"),
    },
    HintRow {
        gesture: "RMB click in the ruler",
        key: message_id!("help-hint-align-measure-clear-measurements-when-stationary"),
    },
    HintRow {
        gesture: "Esc",
        key: message_id!("help-hint-align-measure-close-the-active-measurement-tool"),
    },
];

const CUT_VIEW: &[HintRow] = &[
    HintRow {
        gesture: "LMB click / drag",
        key: message_id!("help-hint-cut-view-plant-or-move-the-cut-disc"),
    },
    HintRow {
        gesture: "Ctrl+wheel in Section",
        key: message_id!("help-hint-cut-view-change-disc-size"),
    },
    HintRow {
        gesture: "Wheel in Section",
        key: message_id!("help-hint-cut-view-zoom-the-section-view"),
    },
    HintRow {
        gesture: "F",
        key: message_id!("help-hint-cut-view-flip-the-kept-half-while-planted"),
    },
    HintRow {
        gesture: "Esc",
        key: message_id!("help-hint-cut-view-unplant-the-disc-or-close-cut-view"),
    },
];

const LAYERS_AND_EXPLORER_PREVIEW: &[HintRow] = &[
    HintRow {
        gesture: "Ctrl+Middle-click",
        key: message_id!("help-hint-layers-preview-hide-the-layer-under-the-pointer"),
    },
    HintRow {
        gesture: "Ctrl+Shift+Middle-click",
        key: message_id!("help-hint-layers-preview-restore-the-last-hidden-layer"),
    },
    HintRow {
        gesture: "Shift+Middle-click",
        key: message_id!("help-hint-layers-preview-toggle-layer-translucency"),
    },
    HintRow {
        gesture: "RMB drag in Explorer Preview",
        key: message_id!("help-hint-layers-preview-orbit-the-preview-model"),
    },
    HintRow {
        gesture: "Wheel in Explorer Preview",
        key: message_id!("help-hint-layers-preview-zoom-the-preview-model"),
    },
    HintRow {
        gesture: "F in Explorer Preview",
        key: message_id!("help-hint-layers-preview-frame-the-preview-model"),
    },
    HintRow {
        gesture: "W in Explorer Preview",
        key: message_id!("help-hint-layers-preview-toggle-preview-wireframe"),
    },
];

/// Contact-reading gestures.
const CONTACTS: &[HintRow] = &[
    HintRow {
        gesture: "RMB on a layer",
        key: message_id!("help-hint-contacts-read-its-occlusal-contacts-against-the-scan-it-bites"),
    },
    HintRow {
        gesture: "Pointer over the map",
        key: message_id!("help-hint-contacts-read-the-contact-depth-under-the-cursor"),
    },
    HintRow {
        gesture: "P",
        key: message_id!("help-hint-contacts-pin-the-depth-at-the-pointer"),
    },
    HintRow {
        gesture: "Red at",
        key: message_id!("help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded"),
    },
    HintRow {
        gesture: "Contacts / Approach",
        key: message_id!("help-hint-contacts-switch-between-marks-only-and-the-whole-approach"),
    },
    HintRow {
        gesture: "Esc",
        key: message_id!("help-hint-contacts-close-the-reading-and-take-the-marks-off-both-scans"),
    },
];

/// Help sections in display order, each with its gesture rows.
pub const ALL_SECTIONS: &[HintSection] = &[
    HintSection {
        key: message_id!("help-section-navigation"),
        rows: NAVIGATION,
    },
    HintSection {
        key: message_id!("help-section-tools"),
        rows: TOOLS,
    },
    HintSection {
        key: message_id!("help-section-mesh-editing"),
        rows: MESH_EDITING,
    },
    HintSection {
        key: message_id!("help-section-sculpt"),
        rows: SCULPT,
    },
    HintSection {
        key: message_id!("help-section-align-measure"),
        rows: ALIGN_AND_MEASURE,
    },
    HintSection {
        key: message_id!("help-section-cut-view"),
        rows: CUT_VIEW,
    },
    HintSection {
        key: message_id!("help-section-contacts"),
        rows: CONTACTS,
    },
    HintSection {
        key: message_id!("help-section-layers-preview"),
        rows: LAYERS_AND_EXPLORER_PREVIEW,
    },
];

const fn contextual_line_key(context: HintContext, scroll_behavior: ScrollBehavior) -> MessageId {
    match context {
        HintContext::Navigation => navigation_line_key(scroll_behavior),
        HintContext::MeshEditing => message_id!("help-hintline-mesh-editing"),
        HintContext::Sculpt => message_id!("help-hintline-sculpt"),
        HintContext::Align => message_id!("help-hintline-align"),
        HintContext::Cut => message_id!("help-hintline-cut"),
        HintContext::Measure => message_id!("help-hintline-measure"),
        HintContext::Contacts => message_id!("help-hintline-contacts"),
    }
}

#[cfg(target_os = "macos")]
const fn navigation_line_key(scroll_behavior: ScrollBehavior) -> MessageId {
    macos_navigation_line_key(scroll_behavior)
}

/// The scroll setting changes the navigation line only on macOS.
#[cfg(not(target_os = "macos"))]
const fn navigation_line_key(_: ScrollBehavior) -> MessageId {
    message_id!("help-hintline-navigation")
}

#[cfg(target_os = "macos")]
const fn macos_navigation_line_key(scroll_behavior: ScrollBehavior) -> MessageId {
    match scroll_behavior {
        ScrollBehavior::Pan => message_id!("help-hintline-navigation-macos-pan"),
        ScrollBehavior::Zoom => message_id!("help-hintline-navigation-macos-zoom"),
    }
}

const fn trackpad_scroll_action_key(scroll_behavior: ScrollBehavior) -> MessageId {
    match scroll_behavior {
        ScrollBehavior::Pan => {
            message_id!("help-hint-navigation-pan-the-camera")
        }
        ScrollBehavior::Zoom => {
            message_id!("help-hint-navigation-zoom-toward-the-pointer")
        }
    }
}

fn contextual_hint_line(hint: ContextualHint, locale: &LocaleManager) -> String {
    locale.tr(contextual_line_key(hint.context, hint.scroll_behavior))
}

/// Draw the contextual hint line in `ui` with a hover tooltip.
pub fn render_contextual_hint(
    ui: &mut egui::Ui,
    hint: ContextualHint,
    ink: egui::Color32,
    locale: &LocaleManager,
) {
    let line = contextual_hint_line(hint, locale);
    let response = ui.add(
        egui::Label::new(
            egui::RichText::new(line.as_str())
                .color(ink)
                .size(metrics::FONT_BODY_PX),
        )
        .truncate(),
    );
    response.on_hover_text(line);
}

#[cfg(test)]
mod tests;
