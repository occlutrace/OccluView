use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_SCENE_MESH_ID: AtomicU64 = AtomicU64::new(1);

/// Stable identity for one mesh layer; survives clone, removal and append.
/// Process-local and not persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SceneMeshId(u64);

impl SceneMeshId {
    /// Return the underlying numeric identifier.
    #[inline]
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

pub(super) fn next_scene_mesh_id() -> SceneMeshId {
    SceneMeshId(NEXT_SCENE_MESH_ID.fetch_add(1, Ordering::Relaxed))
}
