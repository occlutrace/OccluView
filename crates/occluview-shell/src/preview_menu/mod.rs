//! Preview context menu: commands, ids, labels, icons and layout.

mod icons;

pub(crate) use icons::PreviewMenuIcon;

/// Actionable command in the preview context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviewMenuCommand {
    Open,
    FitView,
    ToggleWireframe,
}

impl PreviewMenuCommand {
    // Ids are stable: insert new commands with new numbers, never reuse old ones.
    pub(crate) const fn id(self) -> u32 {
        match self {
            Self::Open => 1,
            Self::FitView => 20,
            Self::ToggleWireframe => 30,
        }
    }

    pub(crate) fn from_id(id: u32) -> Option<Self> {
        MENU_COMMANDS
            .iter()
            .copied()
            .find(|command| command.id() == id)
    }

    pub(crate) const fn label_key(self) -> &'static str {
        match self {
            Self::Open => "shell-preview-open",
            Self::FitView => "shell-preview-fit-view",
            Self::ToggleWireframe => "shell-preview-wireframe",
        }
    }

    pub(crate) const fn icon(self) -> PreviewMenuIcon {
        match self {
            Self::Open => PreviewMenuIcon::Open,
            Self::FitView => PreviewMenuIcon::FitView,
            Self::ToggleWireframe => PreviewMenuIcon::Wireframe,
        }
    }

    pub(crate) const fn is_default(self) -> bool {
        matches!(self, Self::Open)
    }

    pub(crate) const fn is_checkable(self) -> bool {
        matches!(self, Self::ToggleWireframe)
    }
}

const MENU_COMMANDS: [PreviewMenuCommand; 3] = [
    PreviewMenuCommand::Open,
    PreviewMenuCommand::FitView,
    PreviewMenuCommand::ToggleWireframe,
];

/// Preview context-menu entry: a command or a separator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviewMenuEntry {
    Separator,
    Command(PreviewMenuCommand),
}

/// Menu entries in display order.
pub(crate) const PREVIEW_MENU_LAYOUT: &[PreviewMenuEntry] = &[
    PreviewMenuEntry::Command(PreviewMenuCommand::Open),
    PreviewMenuEntry::Separator,
    PreviewMenuEntry::Command(PreviewMenuCommand::FitView),
    PreviewMenuEntry::Command(PreviewMenuCommand::ToggleWireframe),
];

#[cfg(test)]
mod tests {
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
}
