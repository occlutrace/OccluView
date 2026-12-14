use std::path::{Path, PathBuf};

use occluview_formats::FormatKind;
use sha2::{Digest, Sha256};

use super::metadata::ThumbnailFileMetadata;

/// Coalescing identity for one render: content key, output size, and background
/// as `f64` bit patterns.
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

/// Path plus size and modification time of one file version.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(in crate::render_thumb) struct ThumbnailFileCacheKey {
    pub(in crate::render_thumb) path: PathBuf,
    pub(in crate::render_thumb) byte_len: u64,
    pub(in crate::render_thumb) modified_nanos: u128,
}

/// Content identity for copies with the same extension and bytes: format tag, length, and SHA-256.
/// The path is not part of the key.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(in crate::render_thumb) struct ThumbnailFileContentKey {
    format_tag: u8,
    byte_len: u64,
    fingerprint: [u8; 32],
}

/// Stream identity: format tag, length, and SHA-256 of the bytes.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(in crate::render_thumb) struct ThumbnailStreamCacheKey {
    kind_tag: u8,
    byte_len: usize,
    fingerprint: [u8; 32],
}

impl ThumbnailFileCacheKey {
    pub(in crate::render_thumb) fn new(path: &Path, metadata: &ThumbnailFileMetadata) -> Self {
        Self {
            path: path.to_path_buf(),
            byte_len: metadata.byte_len,
            modified_nanos: metadata.modified_nanos,
        }
    }
}

/// Bit patterns of the four `f64` background channels, so bit-identical backgrounds share an entry;
/// `-0.0` and `0.0` are different keys.
pub(in crate::render_thumb) fn thumbnail_background_key(background: [f64; 4]) -> [u64; 4] {
    [
        background[0].to_bits(),
        background[1].to_bits(),
        background[2].to_bits(),
        background[3].to_bits(),
    ]
}

/// Content key over the owned bytes: format tag, length, and SHA-256.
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

/// Cache tag for a path extension; 0 when the extension is not one this build opens.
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

/// SHA-256 over the length, a zero separator byte, and the whole stream.
fn thumbnail_bytes_fingerprint(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes());
    hasher.update([0u8]);
    hasher.update(bytes);
    hasher.finalize().into()
}
