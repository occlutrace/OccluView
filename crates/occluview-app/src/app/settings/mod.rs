//! Settings popup, action dispatch, and settings dialogs.

pub(super) mod actions;
mod about;
pub(super) mod popup;
pub(super) use self::actions as window;
pub(super) use self::popup as panel;
