use super::metadata::ThumbnailFileMetadata;
use super::super::rendering;
use occluview_formats::FormatKind;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_CACHED_THUMBNAILS: usize = 96;
const MAX_CACHED_THUMBNAIL_BYTES: usize = 32 * 1024 * 1024;
/// Size of the fixture that proves the content hash covers interior bytes.
#[cfg(test)]
pub(in crate::render_thumb) const LARGE_CONTENT_FIXTURE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(in crate::render_thumb) enum ThumbnailRequestKey {
    FileContent {
        cache_key: ThumbnailFileContentKey,
        size_px: u16,
        background: [u64; 4],
    },
    Stream {
        cache_key: ThumbnailStreamCacheKey,
        size_px: u16,
        background: [u64; 4],
    },
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(in crate::render_thumb) struct ThumbnailFileCacheKey {
    pub(in crate::render_thumb) path: PathBuf,
    pub(in crate::render_thumb) byte_len: u64,
    pub(in crate::render_thumb) modified_nanos: u128,
}

/// Content identity that lets different paths holding the same mesh share work.
/// Every admitted byte participates in the hash, including interior geometry in
/// large scans. The format tag and byte length prevent cross-format or
/// truncated-file reuse; the admission cap bounds IO, and hashing uses a
/// fixed-size buffer.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(in crate::render_thumb) struct ThumbnailFileContentKey {
    format_tag: u8,
    byte_len: u64,
    fingerprint: [u8; 32],
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(in crate::render_thumb) struct ThumbnailStreamCacheKey {
    kind_tag: u8,
    byte_len: usize,
    fingerprint: [u8; 32],
}

#[derive(Clone, Debug)]
struct CachedThumbnail {
    size_px: u16,
    background: [u64; 4],
    pixels: Vec<u8>,
}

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

impl ThumbnailFileCacheKey {
    pub(in crate::render_thumb) fn new(path: &Path, metadata: &ThumbnailFileMetadata) -> Self {
        Self {
            path: path.to_path_buf(),
            byte_len: metadata.byte_len,
            modified_nanos: metadata.modified_nanos,
        }
    }
}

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
                    rendering::downsample_rgba_premultiplied(&thumb.pixels, thumb.size_px, size_px)
                })
        })?;
        self.touch(key.clone());
        Some(pixels)
    }

    #[cfg(test)]
    pub(in crate::render_thumb) fn insert(&mut self, key: K, size_px: u16, pixels: &[u8]) {
        self.insert_with_background(key, size_px, [0; 4], pixels);
    }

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

pub(in crate::render_thumb) fn thumbnail_background_key(background: [f64; 4]) -> [u64; 4] {
    [
        background[0].to_bits(),
        background[1].to_bits(),
        background[2].to_bits(),
        background[3].to_bits(),
    ]
}

impl Default for ThumbnailFileCache {
    fn default() -> Self {
        Self::new(MAX_CACHED_THUMBNAILS, MAX_CACHED_THUMBNAIL_BYTES)
    }
}

impl Default for ThumbnailFileContentCache {
    fn default() -> Self {
        Self::new(MAX_CACHED_THUMBNAILS, MAX_CACHED_THUMBNAIL_BYTES)
    }
}

impl Default for ThumbnailStreamCache {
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

/// Content key for the bytes that will be parsed: format tag, length, and
/// SHA-256, so copies of one mesh share work. The key covers the owned buffer,
/// so a reopened path cannot mix two files' meshes.
pub(in crate::render_thumb) fn thumbnail_file_content_key(
    path: &Path,
    bytes: &[u8],
) -> ThumbnailFileContentKey {
    let mut hasher = Sha256::new();
    let format_tag = thumbnail_file_format_tag(path);
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    hasher.update([format_tag]);
    hasher.update(byte_len.to_le_bytes());
    hasher.update(bytes);

    ThumbnailFileContentKey {
        format_tag,
        byte_len,
        fingerprint: hasher.finalize().into(),
    }
}

fn thumbnail_file_format_tag(path: &Path) -> u8 {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("stl") => 1,
        Some("ply") => 2,
        Some("obj") => 3,
        Some("glb" | "gltf") => 4,
        Some("3mf") => 5,
        Some("off") => 6,
        _ => 0,
    }
}

impl ThumbnailStreamCacheKey {
    pub(in crate::render_thumb) fn new(kind: FormatKind, bytes: &[u8]) -> Self {
        Self {
            kind_tag: thumbnail_kind_tag(kind),
            byte_len: bytes.len(),
            fingerprint: thumbnail_bytes_fingerprint(bytes),
        }
    }
}

fn thumbnail_kind_tag(kind: FormatKind) -> u8 {
    match kind {
        FormatKind::Stl => 1,
        FormatKind::Ply => 2,
        FormatKind::Obj => 3,
        FormatKind::Gltf => 4,
        FormatKind::Threemf => 5,
        FormatKind::Off => 6,
    }
}

fn thumbnail_bytes_fingerprint(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes());
    hasher.update([0u8]);
    hasher.update(bytes);
    hasher.finalize().into()
}
