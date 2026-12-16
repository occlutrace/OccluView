//! Stable identities shared by tool controllers and workspace operations.

use std::num::NonZeroU64;

macro_rules! define_scene_id {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub NonZeroU64);

        impl $name {
            pub const INITIAL: Self = Self(NonZeroU64::MIN);

            #[must_use]
            pub const fn get(self) -> u64 {
                self.0.get()
            }

            /// Builds an identity from a raw value; zero is rejected.
            #[must_use]
            pub const fn from_raw_for_test(value: u64) -> Option<Self> {
                match NonZeroU64::new(value) {
                    Some(value) => Some(Self(value)),
                    None => None,
                }
            }
        }
    };
}

define_scene_id!(
    SceneId,
    "Identity of a workspace scene; never derived from its name or position."
);

define_scene_id!(
    SceneEpoch,
    "Monotonic lifetime token that distinguishes reuse after undo or replacement."
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SceneKey {
    pub id: SceneId,
    pub epoch: SceneEpoch,
}

impl SceneKey {
    pub const INITIAL: Self = Self::new(SceneId::INITIAL, SceneEpoch::INITIAL);

    #[must_use]
    pub const fn new(id: SceneId, epoch: SceneEpoch) -> Self {
        Self { id, epoch }
    }

    /// Builds a key from raw identity values; zero is rejected.
    #[must_use]
    pub const fn from_raw_for_test(id: u64, epoch: u64) -> Option<Self> {
        let Some(id) = SceneId::from_raw_for_test(id) else {
            return None;
        };
        let Some(epoch) = SceneEpoch::from_raw_for_test(epoch) else {
            return None;
        };
        Some(Self::new(id, epoch))
    }
}
