use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::sync::Mutex;

use super::super::rendering;
use super::keys::{ThumbnailFileCacheKey, ThumbnailFileContentKey, ThumbnailStreamCacheKey};

/// Keys kept per cache. One key may hold several sizes before the least recently used key is evicted.
const MAX_CACHED_THUMBNAILS: usize = 96;
/// Packed RGBA bytes held by one cache, across all keys and sizes.
const MAX_CACHED_THUMBNAIL_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug)]
struct CachedThumbnail {
    size_px: u16,
    background: [u64; 4],
    pixels: Vec<u8>,
}

/// LRU map from a cache key to its bitmaps at several sizes and backgrounds.
/// A missing size reuses the smallest larger one that divides evenly; when the key
/// count or RGBA byte total exceeds budget, the least recently used key is evicted.
pub(in crate::render_thumb) struct ThumbnailCache<K> {
    order: VecDeque<K>,
    entries: HashMap<K, Vec<CachedThumbnail>>,
    total_bytes: usize,
    max_files: usize,
    max_bytes: usize,
}

pub(in crate::render_thumb) type ThumbnailFileCache = ThumbnailCache<ThumbnailFileCacheKey>;
pub(in crate::render_thumb) type ThumbnailFileContentCache =
    ThumbnailCache<ThumbnailFileContentKey>;
pub(in crate::render_thumb) type ThumbnailStreamCache = ThumbnailCache<ThumbnailStreamCacheKey>;

impl<K> ThumbnailCache<K>
where
    K: Clone + Eq + Hash,
{
    pub(in crate::render_thumb) fn new(max_files: usize, max_bytes: usize) -> Self {
        Self {
            order: VecDeque::new(),
            entries: HashMap::new(),
            total_bytes: 0,
            max_files,
            max_bytes,
        }
    }

    #[cfg(test)]
    pub(in crate::render_thumb) fn get(&mut self, key: &K, size_px: u16) -> Option<Vec<u8>> {
        self.get_with_background(key, size_px, [0; 4])
    }

    /// Exact size and background hit, otherwise the smallest larger cached size that
    /// divides evenly, downsampled with alpha-weighted color. A hit refreshes recency.
    pub(in crate::render_thumb) fn get_with_background(
        &mut self,
        key: &K,
        size_px: u16,
        background: [u64; 4],
    ) -> Option<Vec<u8>> {
        let pixels = self.entries.get(key).and_then(|thumbnails| {
            if let Some(exact) = thumbnails
                .iter()
                .find(|thumb| thumb.size_px == size_px && thumb.background == background)
            {
                return Some(exact.pixels.clone());
            }
            thumbnails
                .iter()
                .filter(|thumb| {
                    thumb.background == background
                        && size_px > 0
                        && thumb.size_px > size_px
                        && thumb.size_px % size_px == 0
                })
                .min_by_key(|thumb| thumb.size_px)
                .map(|thumb| {
                    rendering::downsample_rgba_alpha_weighted(&thumb.pixels, thumb.size_px, size_px)
                })
        })?;
        self.touch(key.clone());
        Some(pixels)
    }

    #[cfg(test)]
    pub(in crate::render_thumb) fn insert(&mut self, key: K, size_px: u16, pixels: &[u8]) {
        self.insert_with_background(key, size_px, [0; 4], pixels);
    }

    /// Store `pixels` as `size_px` square RGBA8, replacing the same size and background.
    /// `pixels` must hold `size_px * size_px * 4` bytes; a downsampling lookup indexes it
    /// as that size.
    pub(in crate::render_thumb) fn insert_with_background(
        &mut self,
        key: K,
        size_px: u16,
        background: [u64; 4],
        pixels: &[u8],
    ) {
        let thumbnails = self.entries.entry(key.clone()).or_default();
        if let Some(existing) = thumbnails
            .iter_mut()
            .find(|thumb| thumb.size_px == size_px && thumb.background == background)
        {
            self.total_bytes = self
                .total_bytes
                .saturating_sub(existing.pixels.len())
                .saturating_add(pixels.len());
            existing.pixels.clear();
            existing.pixels.extend_from_slice(pixels);
        } else {
            self.total_bytes = self.total_bytes.saturating_add(pixels.len());
            thumbnails.push(CachedThumbnail {
                size_px,
                background,
                pixels: pixels.to_vec(),
            });
            thumbnails.sort_by_key(|thumb| thumb.size_px);
        }
        self.touch(key);
        self.evict_to_budget();
    }

    fn touch(&mut self, key: K) {
        if let Some(position) = self.order.iter().position(|existing| existing == &key) {
            let _ = self.order.remove(position);
        }
        self.order.push_back(key);
    }

    fn evict_to_budget(&mut self) {
        while self.order.len() > self.max_files || self.total_bytes > self.max_bytes {
            let Some(oldest_key) = self.order.pop_front() else {
                break;
            };
            if let Some(thumbnails) = self.entries.remove(&oldest_key) {
                for thumbnail in thumbnails {
                    self.total_bytes = self.total_bytes.saturating_sub(thumbnail.pixels.len());
                }
            }
        }
    }
}

impl<K: Clone + Eq + Hash> Default for ThumbnailCache<K> {
    fn default() -> Self {
        Self::new(MAX_CACHED_THUMBNAILS, MAX_CACHED_THUMBNAIL_BYTES)
    }
}

pub(in crate::render_thumb) fn thumbnail_file_cache() -> &'static Mutex<ThumbnailFileCache> {
    super::super::THUMBNAIL_FILE_CACHE.get_or_init(|| Mutex::new(ThumbnailFileCache::default()))
}

pub(in crate::render_thumb) fn thumbnail_file_content_cache(
) -> &'static Mutex<ThumbnailFileContentCache> {
    super::super::THUMBNAIL_FILE_CONTENT_CACHE
        .get_or_init(|| Mutex::new(ThumbnailFileContentCache::default()))
}

pub(in crate::render_thumb) fn thumbnail_stream_cache() -> &'static Mutex<ThumbnailStreamCache> {
    super::super::THUMBNAIL_STREAM_CACHE.get_or_init(|| Mutex::new(ThumbnailStreamCache::default()))
}
