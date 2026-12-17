//! Stable identities used by the workspace and its asynchronous operations.

use std::num::NonZeroU64;

pub(crate) use occluview_tools::ids::{SceneEpoch, SceneId, SceneKey};

macro_rules! define_pane_id {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub(crate) struct $name(NonZeroU64);

        impl $name {
            pub(crate) const INITIAL: Self = Self(NonZeroU64::MIN);

            #[must_use]
            pub(crate) const fn get(self) -> u64 {
                self.0.get()
            }

            #[cfg(test)]
            pub(crate) const fn from_raw_for_test(value: u64) -> Option<Self> {
                match NonZeroU64::new(value) {
                    Some(value) => Some(Self(value)),
                    None => None,
                }
            }
        }
    };
}

define_pane_id!(
    PaneId,
    "Identity of one workspace view; never derived from its screen position."
);

/// Checked identity source that never reuses or wraps a value.
#[derive(Clone, Debug)]
pub(in crate::app) struct IdAllocator {
    scene: Option<NonZeroU64>,
    pane: Option<NonZeroU64>,
    epoch: Option<NonZeroU64>,
}

impl IdAllocator {
    /// First identity is one. Production starts with `new_with_initial_scene`.
    #[cfg(test)]
    #[must_use]
    pub(in crate::app) const fn new() -> Self {
        Self {
            scene: NonZeroU64::new(1),
            pane: NonZeroU64::new(1),
            epoch: NonZeroU64::new(1),
        }
    }

    /// Allocator plus the initial scene key and pane; the next allocation starts at two.
    #[must_use]
    pub(in crate::app) const fn new_with_initial_scene() -> (Self, SceneKey, PaneId) {
        (
            Self {
                scene: NonZeroU64::new(2),
                pane: NonZeroU64::new(2),
                epoch: NonZeroU64::new(2),
            },
            SceneKey::INITIAL,
            PaneId::INITIAL,
        )
    }

    fn allocate_scene_id(&mut self) -> Result<SceneId, IdExhausted> {
        Self::take_next(&mut self.scene).map(SceneId)
    }

    /// Next scene id without consuming it; names a scene before it is allocated.
    pub(in crate::app) fn peek_scene_id(&self) -> Option<SceneId> {
        self.scene.map(SceneId)
    }

    pub(in crate::app) fn allocate_pane_id(&mut self) -> Result<PaneId, IdExhausted> {
        Self::take_next(&mut self.pane).map(PaneId)
    }

    pub(in crate::app) fn allocate_scene_epoch(&mut self) -> Result<SceneEpoch, IdExhausted> {
        Self::take_next(&mut self.epoch).map(SceneEpoch)
    }

    pub(in crate::app) fn allocate_scene_key(
        &mut self,
        id: SceneId,
    ) -> Result<SceneKey, IdExhausted> {
        Ok(SceneKey::new(id, self.allocate_scene_epoch()?))
    }

    /// Allocate a fresh scene identity and its first lifetime token.
    pub(in crate::app) fn allocate_scene(&mut self) -> Result<SceneKey, IdExhausted> {
        let id = self.allocate_scene_id()?;
        self.allocate_scene_key(id)
    }

    fn take_next(next: &mut Option<NonZeroU64>) -> Result<NonZeroU64, IdExhausted> {
        let value = next.take().ok_or(IdExhausted)?;
        *next = value.get().checked_add(1).and_then(NonZeroU64::new);
        Ok(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct IdExhausted;

impl std::fmt::Display for IdExhausted {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("workspace identity space exhausted")
    }
}

impl std::error::Error for IdExhausted {}

#[cfg(test)]
mod tests;
