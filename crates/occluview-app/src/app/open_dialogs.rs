//! Which prompts, dialogs, popups and the report window own input ahead of the viewport.

/// Input-owning surfaces in front of the viewport. The flags are independent:
/// An error can arrive while the unsaved-changes prompt is up.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct OpenDialogs(u8);

impl OpenDialogs {
    const CLOSE_GUARD: u8 = 1 << 0;
    const PENDING_REPLACE: u8 = 1 << 1;
    const ERROR: u8 = 1 << 2;
    const ANY_POPUP: u8 = 1 << 3;
    const INFORMATION_DIALOG: u8 = 1 << 4;
    const SCENE_REPORT: u8 = 1 << 5;

    pub(super) const fn close_guard(mut self, open: bool) -> Self {
        if open {
            self.0 |= Self::CLOSE_GUARD;
        }
        self
    }

    pub(super) const fn pending_replace(mut self, open: bool) -> Self {
        if open {
            self.0 |= Self::PENDING_REPLACE;
        }
        self
    }

    pub(super) const fn error(mut self, open: bool) -> Self {
        if open {
            self.0 |= Self::ERROR;
        }
        self
    }

    pub(super) const fn any_popup(mut self, open: bool) -> Self {
        if open {
            self.0 |= Self::ANY_POPUP;
        }
        self
    }

    pub(super) const fn information_dialog(mut self, open: bool) -> Self {
        if open {
            self.0 |= Self::INFORMATION_DIALOG;
        }
        self
    }

    pub(super) const fn scene_report(mut self, open: bool) -> Self {
        if open {
            self.0 |= Self::SCENE_REPORT;
        }
        self
    }

    /// True when any surface that must take input ahead of the viewport is open.
    pub(super) const fn any(self) -> bool {
        self.0 != 0
    }

    #[cfg(test)]
    const fn has(self, flag: u8) -> bool {
        self.0 & flag != 0
    }

    #[cfg(test)]
    fn terms(self) -> [(&'static str, bool); 6] {
        [
            ("close_guard", self.has(Self::CLOSE_GUARD)),
            ("pending_replace", self.has(Self::PENDING_REPLACE)),
            ("error", self.has(Self::ERROR)),
            ("settings_popup", self.has(Self::ANY_POPUP)),
            ("information_dialog", self.has(Self::INFORMATION_DIALOG)),
            ("repair_report", self.has(Self::SCENE_REPORT)),
        ]
    }

    #[cfg(test)]
    fn none_open() -> Self {
        Self::default()
    }

    #[cfg(test)]
    fn with_term(index: usize) -> Self {
        match index {
            0 => Self::default().close_guard(true),
            1 => Self::default().pending_replace(true),
            2 => Self::default().error(true),
            3 => Self::default().any_popup(true),
            4 => Self::default().information_dialog(true),
            _ => Self::default().scene_report(true),
        }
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
