//! Test-only wrappers for thumbnail cache assertions.

use std::hash::Hash;
use std::path::Path;

use super::ThumbnailFileMetadata;
use super::keys::ThumbnailFileCacheKey;
use super::lru::ThumbnailCache;
pub(in crate::render_thumb) use super::lru::{ThumbnailFileCache, ThumbnailStreamCache};
use super::metadata;
use crate::ThumbnailError;

/// Reads file metadata for cache-key fixtures.
pub(in crate::render_thumb) fn thumbnail_file_metadata(
    path: &Path,
) -> Result<ThumbnailFileMetadata, ThumbnailError> {
    metadata::thumbnail_file_metadata(path)
}

pub(in crate::render_thumb) fn thumbnail_file_cache_key(
    path: &Path,
    metadata: &ThumbnailFileMetadata,
) -> ThumbnailFileCacheKey {
    let fingerprint =
        metadata::thumbnail_file_fingerprint(path, metadata.byte_len).expect("fixture fingerprint");
    ThumbnailFileCacheKey::new(path, metadata, fingerprint)
}

impl<K> ThumbnailCache<K>
where
    K: Clone + Eq + Hash,
{
    /// Exact cache lookup with a transparent background.
    pub(in crate::render_thumb) fn get(&mut self, key: &K, size_px: u16) -> Option<Vec<u8>> {
        self.get_with_background(key, size_px, [0; 4])
    }

    /// Inserts pixels with a transparent background.
    pub(in crate::render_thumb) fn insert(&mut self, key: K, size_px: u16, pixels: &[u8]) {
        self.insert_with_background(key, size_px, [0; 4], pixels);
    }
}
