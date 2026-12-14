#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SelectGesture {
    /// Drag sweeps a rectangle; a click marks the face under the cursor.
    #[default]
    Marquee,
    /// Drag samples a freehand outline and clicks add vertices; with three or
    /// more points, Enter, a double-click, or a press near the first point closes it.
    Lasso,
    /// A click selects the connected component; drags go to the camera.
    Object,
}
