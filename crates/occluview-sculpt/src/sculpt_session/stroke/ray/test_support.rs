//! Test-only raycast helper with welded brush normals.

use glam::DVec3;

use super::SculptSession;
use crate::sculpt_session::SculptRayConstraints;

impl SculptSession {
    /// [`Self::raycast_visible`] with the hit normal blended from welded brush normals.
    pub(in crate::sculpt_session) fn raycast_visible_for_brush(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
    ) -> Option<(DVec3, DVec3)> {
        self.raycast_visible_with_normal(origin, dir, constraints, true)
    }
}
