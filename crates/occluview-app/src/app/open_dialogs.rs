//! Which prompts, dialogs, popups and the report window own input ahead of the viewport.

/// Input-owning surfaces in front of the viewport. The flags are independent:
/// an error can arrive while the unsaved-changes prompt is up.
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per independent input-owning surface"
)]
#[derive(Clone, Copy)]
pub(super) struct OpenDialogs {
    pub(super) close_guard: bool,
    pub(super) pending_replace: bool,
    pub(super) error: bool,
    pub(super) any_popup: bool,
    pub(super) information_dialog: bool,
    pub(super) scene_report: bool,
}

impl OpenDialogs {
    /// True when any surface that must take input ahead of the viewport is open.
    pub(super) fn any(self) -> bool {
        self.close_guard
            || self.pending_replace
            || self.error
            || self.any_popup
            || self.information_dialog
            || self.scene_report
    }

    #[cfg(test)]
    fn terms(self) -> [(&'static str, bool); 6] {
        [
            ("close_guard", self.close_guard),
            ("pending_replace", self.pending_replace),
            ("error", self.error),
            ("settings_popup", self.any_popup),
            ("information_dialog", self.information_dialog),
            ("repair_report", self.scene_report),
        ]
    }

    #[cfg(test)]
    fn none_open() -> Self {
        Self {
            close_guard: false,
            pending_replace: false,
            error: false,
            any_popup: false,
            information_dialog: false,
            scene_report: false,
        }
    }

    #[cfg(test)]
    fn with_term(index: usize) -> Self {
        let mut dialogs = Self::none_open();
        match index {
            0 => dialogs.close_guard = true,
            1 => dialogs.pending_replace = true,
            2 => dialogs.error = true,
            3 => dialogs.any_popup = true,
            4 => dialogs.information_dialog = true,
            _ => dialogs.scene_report = true,
        }
        dialogs
    }
}

#[cfg(test)]
mod tests {
    use super::OpenDialogs;

    #[test]
    fn every_dialog_on_its_own_holds_escape_back() {
        for index in 0..OpenDialogs::none_open().terms().len() {
            let dialogs = OpenDialogs::with_term(index);
            let (name, _) = dialogs.terms()[index];
            assert!(
                dialogs.any(),
                "{name} alone must still count as a dialog in front"
            );
        }
    }

    #[test]
    fn nothing_open_lets_escape_through_to_the_tool() {
        assert!(!OpenDialogs::none_open().any());
    }
}
