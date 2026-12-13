/// Primary selection gesture; variants are mutually exclusive. Surface versus
/// through-mesh is a separate flag that refines Marquee and Lasso.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SelectGesture {
    /// Drag sweeps a rectangle; a stationary click marks the face under the cursor.
    #[default]
    Marquee,
    /// Freehand outline; marks every triangle it encloses.
    Lasso,
    /// Stationary click selects the whole connected component; drags go to the camera.
    Object,
}
