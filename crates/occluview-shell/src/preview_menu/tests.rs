use super::*;

#[test]
fn retired_actions_cannot_be_dispatched() {
    for id in [0, 2, 10, 11, 12, 13, 40] {
        assert_eq!(PreviewMenuCommand::from_id(id), None);
    }
    for command in MENU_COMMANDS {
        assert_eq!(PreviewMenuCommand::from_id(command.id()), Some(command));
    }
}

#[test]
fn layout_commands_resolve_and_have_unique_ids() {
    let mut ids = Vec::new();
    for entry in PREVIEW_MENU_LAYOUT {
        if let PreviewMenuEntry::Command(command) = entry {
            assert!(!ids.contains(&command.id()));
            ids.push(command.id());
            assert_eq!(PreviewMenuCommand::from_id(command.id()), Some(*command));
        }
    }
    assert_eq!(ids.len(), MENU_COMMANDS.len());
}

#[test]
fn open_is_default_and_wireframe_is_the_only_checkable_command() {
    assert!(PreviewMenuCommand::Open.is_default());
    assert!(!PreviewMenuCommand::FitView.is_default());
    assert!(!PreviewMenuCommand::ToggleWireframe.is_default());
    assert!(PreviewMenuCommand::ToggleWireframe.is_checkable());
    assert!(!PreviewMenuCommand::Open.is_checkable());
    assert!(!PreviewMenuCommand::FitView.is_checkable());
}
