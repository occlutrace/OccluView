//! Selection gesture mode used by edit-mode pointer input.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SelectGesture {
    #[default]
    Marquee,
    /// Drag samples a freehand outline; Enter, a double-click, or a press near the first
    /// point closes it.
    Lasso,
    /// A click selects the connected component; drags go to the camera.
    Object,
}
