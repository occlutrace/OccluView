//! Thumbnail cache keys, pixel LRUs, and file metadata snapshots.

mod keys;
mod lru;
mod metadata;

pub(super) use keys::{
    ThumbnailFileCacheKey, ThumbnailFileContentKey, ThumbnailRequestKey, ThumbnailStreamCacheKey,
    thumbnail_background_key, thumbnail_file_content_key,
};
#[cfg(test)]
pub(super) use lru::{ThumbnailFileCache, ThumbnailStreamCache};
pub(super) use lru::{thumbnail_file_cache, thumbnail_file_content_cache, thumbnail_stream_cache};
#[cfg(test)]
pub(super) use metadata::thumbnail_file_metadata;
pub(super) use metadata::{
    ThumbnailFileMetadata, thumbnail_file_changed_since, thumbnail_file_metadata_and_regular,
    thumbnail_file_metadata_from_std,
};
