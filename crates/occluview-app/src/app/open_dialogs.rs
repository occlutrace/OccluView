//! Which modal dialogs are in front of the viewport.

/// Dialogs that can sit in front of the viewport. Tools ask this set so Escape
/// always belongs to the dialog in front.
// Independent flags: an error can arrive while the unsaved-changes prompt is up.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy)]
pub(super) struct OpenDialogs {
    pub(super) close_guard: bool,
    pub(super) pending_replace: bool,
    pub(super) error: bool,
    /// Any egui popup is open (settings, recent files, either context menu).
    pub(super) any_popup: bool,
    pub(super) information_dialog: bool,
    pub(super) scene_report: bool,
}

impl OpenDialogs {
    /// True when anything modal is in front of the viewport.
    pub(super) fn any(self) -> bool {
        self.close_guard
            || self.pending_replace
            || self.error
            || self.any_popup
            || self.information_dialog
            || self.scene_report
    }

    /// Every flag, paired with the name a failing test should print.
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
mod open_dialogs_tests {
    use super::OpenDialogs;

    #[test]
    fn every_dialog_on_its_own_holds_escape_back() {
        // Dropping any single term lets Escape reach the tool behind that
        // dialog when it is the only one up; for Align Scans that puts every
        // scan back where it started.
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
        // The other half: a predicate that always says "a dialog is open"
        // would pass the test above and make Escape useless everywhere.
        assert!(!OpenDialogs::none_open().any());
    }
}
