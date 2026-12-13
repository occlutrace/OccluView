/// Primary selection gesture. The variants are mutually exclusive.
/// Surface/through-mesh is a separate flag that refines Marquee and Lasso.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SelectGesture {
    /// Default resting gesture: a primary drag sweeps a marquee rectangle and a
    /// stationary primary click marks the single face under the cursor.
    #[default]
    Marquee,
    /// Freehand lasso: primary presses/drag place an outline that marks every
    /// triangle it encloses (the dental CAD "Mark triangles" semantics).
    Lasso,
    /// Object pick: a stationary primary click selects the whole connected
    /// component (one object of a multi-object STL) under the cursor. A drag is
    /// left to the camera.
    Object,
}
