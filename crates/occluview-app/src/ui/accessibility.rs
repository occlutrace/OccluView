//! AccessKit metadata for custom-painted controls.

use eframe::egui::{Response, WidgetInfo, WidgetType};

/// Report `response` as a button with `label`; `Some(selected)` reports the toggle state.
pub(crate) fn button(response: &Response, label: &str, enabled: bool, selected: Option<bool>) {
    response.widget_info(|| match selected {
        Some(selected) => WidgetInfo::selected(WidgetType::Button, enabled, selected, label),
        None => WidgetInfo::labeled(WidgetType::Button, enabled, label),
    });
}

/// Report `response` as a link with `label`.
pub(crate) fn link(response: &Response, label: &str, enabled: bool) {
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Link, enabled, label));
}

/// Report `response` as a slider at `value`.
pub(crate) fn slider(response: &Response, label: &str, enabled: bool, value: f64) {
    response.widget_info(|| WidgetInfo::slider(enabled, value, label));
}

/// Report `response` as a numeric drag value with `label`.
pub(crate) fn spin_button(response: &Response, label: &str, enabled: bool) {
    response.widget_info(|| WidgetInfo::labeled(WidgetType::DragValue, enabled, label));
}

/// Report `response` as a panel titled `label`, always enabled.
pub(crate) fn panel(response: &Response, label: &str) {
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Panel, true, label));
}

/// Report `response` as a read-only, disabled text field with `label` and `value`.
pub(crate) fn read_only_text(response: &Response, label: &str, value: &str) {
    response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(false, value, value, "");
        info.label = Some(label.to_owned());
        info
    });
}
