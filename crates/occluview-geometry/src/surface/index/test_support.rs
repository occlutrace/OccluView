//! Test-only query hint access on the surface scratch type.

use glam::DVec3;

use super::SurfaceQueryScratch;

impl SurfaceQueryScratch {
    /// Hint recorded by the last query, if any.
    pub(super) fn facet_hint(&self) -> Option<(usize, [DVec3; 3])> {
        self.hint
    }

    /// Prefer `hint` for the next query; `None` keeps the preceding hint.
    pub(super) fn set_facet_hint(&mut self, hint: Option<(usize, [DVec3; 3])>) {
        if let Some(hint) = hint {
            self.hint = Some(hint);
        }
    }
}
