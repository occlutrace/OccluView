use super::*;

#[test]
fn only_tool_requests_require_undo_preservation() {
    let actions = ToolbarActions::default();
    assert!(!actions.tools.requests_preserve_undo());

    let mut actions = ToolbarActions::default();
    actions.tools.measure = Some(MeasureMode::Ruler);
    assert!(actions.tools.requests_preserve_undo());

    let mut actions = ToolbarActions::default();
    actions.files.add_files = true;
    assert!(!actions.tools.requests_preserve_undo());
}

#[test]
fn toolbar_shortcuts_keep_their_required_modifiers() {
    let shortcuts = ToolbarShortcuts::new();
    assert_eq!(shortcuts.open.modifiers, egui::Modifiers::COMMAND);
    assert_eq!(shortcuts.cut.modifiers, egui::Modifiers::NONE);
    assert_eq!(shortcuts.cut.logical_key, egui::Key::C);
}
