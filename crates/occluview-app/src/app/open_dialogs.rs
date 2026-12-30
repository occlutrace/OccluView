//! Which prompts, dialogs, popups and the report window own input ahead of the viewport.

/// Input-owning surfaces in front of the viewport. The flags are independent:
/// An error can arrive while the unsaved-changes prompt is up.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct OpenDialogs(u8);

/// Number of terms reported by the test accessor.
#[cfg(test)]
const DIALOG_TERM_COUNT: usize = 7;
/// Test term index of the popup flag.
#[cfg(test)]
const ANY_POPUP_TERM_INDEX: usize = 3;
/// Test term index of the information dialog flag.
#[cfg(test)]
const INFORMATION_DIALOG_TERM_INDEX: usize = 4;
/// Test term index of the scene report flag.
#[cfg(test)]
const SCENE_REPORT_TERM_INDEX: usize = 5;

impl OpenDialogs {
    const CLOSE_GUARD: u8 = 1 << 0;
    const PENDING_REPLACE: u8 = 1 << 1;
    const ERROR: u8 = 1 << 2;
    const ANY_POPUP: u8 = 1 << 3;
    const INFORMATION_DIALOG: u8 = 1 << 4;
    const SCENE_REPORT: u8 = 1 << 5;
    const PENDING_REMOVAL: u8 = 1 << 6;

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

    pub(super) const fn pending_removal(mut self, open: bool) -> Self {
        if open {
            self.0 |= Self::PENDING_REMOVAL;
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
    fn terms(self) -> [(&'static str, bool); DIALOG_TERM_COUNT] {
        [
            ("close_guard", self.has(Self::CLOSE_GUARD)),
            ("pending_replace", self.has(Self::PENDING_REPLACE)),
            ("error", self.has(Self::ERROR)),
            ("settings_popup", self.has(Self::ANY_POPUP)),
            ("information_dialog", self.has(Self::INFORMATION_DIALOG)),
            ("repair_report", self.has(Self::SCENE_REPORT)),
            ("pending_removal", self.has(Self::PENDING_REMOVAL)),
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
            ANY_POPUP_TERM_INDEX => Self::default().any_popup(true),
            INFORMATION_DIALOG_TERM_INDEX => Self::default().information_dialog(true),
            SCENE_REPORT_TERM_INDEX => Self::default().scene_report(true),
            _ => Self::default().pending_removal(true),
        }
    }
}

#[cfg(test)]
mod tests;
