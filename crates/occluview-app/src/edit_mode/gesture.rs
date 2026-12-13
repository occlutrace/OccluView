#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SelectGesture {
    /// Drag sweeps a rectangle; a click marks the face under the cursor.
    #[default]
    Marquee,
    Lasso,
    /// A click selects the connected component; drags go to the camera.
    Object,
}
