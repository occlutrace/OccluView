//! Cache identity, size fallback, eviction, and content-key behavior.

#![allow(
    clippy::float_cmp,
    reason = "cache tests compare exact cached pixel fixtures"
)]

use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use occluview_formats::FormatKind;
use occluview_formats::dispatch::read_opened_file_bytes_with_limit;
use occluview_formats::probe::probe;
use occluview_render::ThumbnailSpec;

use crate::render_thumb::file::file_thumbnail_can_share_primary_bytes;
use crate::render_thumb::loading::load_thumbnail_mesh_from_opened_file;

use super::*;

/// Fixture size for the interior-byte hash tests.
const LARGE_CONTENT_FIXTURE_BYTES: u64 = 64 * 1024 * 1024;

fn file_content_key_from_path(path: &Path) -> ThumbnailFileContentKey {
    let bytes = fs::read(path).expect("read file fixture bytes");
    thumbnail_file_content_key(path, &bytes)
}

#[test]
fn file_thumbnail_cache_hits_exact_size_without_rerender() {
    let mut cache = cache::test_support::ThumbnailFileCache::default();
    let key = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/a.stl"),
        byte_len: 123,
        modified_nanos: 456,
        fingerprint: [0; 32],
    };
    let pixels = vec![7_u8; 32 * 32 * 4];
    cache.insert(key.clone(), 32, &pixels);
    assert_eq!(cache.get(&key, 32), Some(pixels));
}

#[test]
fn file_thumbnail_cache_downscales_divisible_larger_size() {
    let mut cache = cache::test_support::ThumbnailFileCache::default();
    let key = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/a.stl"),
        byte_len: 123,
        modified_nanos: 456,
        fingerprint: [0; 32],
    };
    let pixels = transparent_edge_pixels_2x2();
    cache.insert(key.clone(), 2, &pixels);
    assert_eq!(cache.get(&key, 1), Some(transparent_edge_pixels_1x1()));
}

#[test]
fn file_thumbnail_cache_downscales_the_smallest_divisible_larger_size() {
    let mut cache = cache::test_support::ThumbnailFileCache::default();
    let key = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/a.stl"),
        byte_len: 123,
        modified_nanos: 456,
        fingerprint: [0; 32],
    };
    let large = vec![9_u8; 8 * 8 * 4];
    let small = vec![7_u8; 4 * 4 * 4];
    cache.insert(key.clone(), 8, &large);
    cache.insert(key.clone(), 4, &small);
    assert_eq!(cache.get(&key, 2), Some(vec![7_u8; 2 * 2 * 4]));
}

#[test]
fn thumbnail_cache_get_refreshes_recency_before_eviction() {
    let mut cache = cache::test_support::ThumbnailFileCache::new(2, 4 * 1024 * 1024);
    let first = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/lru-first.stl"),
        byte_len: 10,
        modified_nanos: 1,
        fingerprint: [0; 32],
    };
    let second = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/lru-second.stl"),
        byte_len: 11,
        modified_nanos: 2,
        fingerprint: [0; 32],
    };
    let third = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/lru-third.stl"),
        byte_len: 12,
        modified_nanos: 3,
        fingerprint: [0; 32],
    };
    let pixels = vec![1_u8; 4 * 4 * 4];
    cache.insert(first.clone(), 4, &pixels);
    cache.insert(second.clone(), 4, &pixels);
    assert_eq!(cache.get(&first, 4), Some(pixels.clone()));
    cache.insert(third.clone(), 4, &pixels);
    assert_eq!(cache.get(&first, 4), Some(pixels.clone()));
    assert!(cache.get(&second, 4).is_none());
}

#[test]
fn thumbnail_cache_keeps_background_variants_isolated() {
    let mut cache = cache::test_support::ThumbnailFileCache::default();
    let key = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/background.stl"),
        byte_len: 123,
        modified_nanos: 456,
        fingerprint: [0; 32],
    };
    let dark = vec![8_u8; 16 * 16 * 4];
    let light = vec![240_u8; 16 * 16 * 4];

    cache.insert_with_background(key.clone(), 16, [0; 4], &dark);
    cache.insert_with_background(key.clone(), 16, [1, 0, 0, 0], &light);

    assert_eq!(cache.get_with_background(&key, 16, [0; 4]), Some(dark));
    assert_eq!(
        cache.get_with_background(&key, 16, [1, 0, 0, 0]),
        Some(light)
    );
}

#[test]
fn thumbnail_cache_skips_larger_sizes_that_do_not_divide_evenly() {
    let mut cache = cache::test_support::ThumbnailFileCache::default();
    let key = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/nondivisible.stl"),
        byte_len: 123,
        modified_nanos: 456,
        fingerprint: [0; 32],
    };
    let pixels = vec![1_u8; 4 * 4 * 4];
    cache.insert(key.clone(), 4, &pixels);
    assert_eq!(cache.get(&key, 3), None);
}

#[test]
fn file_thumbnail_cache_evicts_oldest_files_to_stay_bounded() {
    let mut cache = cache::test_support::ThumbnailFileCache::new(1, 4 * 1024 * 1024);
    let first = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/first.stl"),
        byte_len: 10,
        modified_nanos: 1,
        fingerprint: [0; 32],
    };
    let second = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/second.stl"),
        byte_len: 11,
        modified_nanos: 2,
        fingerprint: [0; 32],
    };
    let pixels = vec![1_u8; 16 * 16 * 4];
    cache.insert(first.clone(), 16, &pixels);
    cache.insert(second.clone(), 16, &pixels);
    assert!(cache.get(&first, 16).is_none());
    assert_eq!(cache.get(&second, 16), Some(pixels));
}

#[test]
fn thumbnail_cache_evicts_oldest_entry_when_byte_budget_is_exceeded() {
    let mut cache = cache::test_support::ThumbnailFileCache::new(4, 96);
    let first = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/byte-exceeded-first.stl"),
        byte_len: 10,
        modified_nanos: 1,
        fingerprint: [0; 32],
    };
    let second = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/byte-exceeded-second.stl"),
        byte_len: 11,
        modified_nanos: 2,
        fingerprint: [0; 32],
    };
    let pixels = vec![5_u8; 4 * 4 * 4];
    cache.insert(first.clone(), 4, &pixels);
    cache.insert(second.clone(), 4, &pixels);
    assert!(cache.get(&first, 4).is_none());
    assert_eq!(cache.get(&second, 4), Some(pixels));
}

#[test]
fn stream_thumbnail_cache_key_changes_when_kind_or_bytes_change() {
    let obj = cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, b"v 0 0 0\nf 1 1 1\n");
    let obj_copy = cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, b"v 0 0 0\nf 1 1 1\n");
    let stl = cache::ThumbnailStreamCacheKey::new(FormatKind::Stl, b"v 0 0 0\nf 1 1 1\n");
    let obj_variant = cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, b"v 0 0 1\nf 1 1 1\n");

    assert_eq!(obj, obj_copy);
    assert_ne!(obj, stl);
    assert_ne!(obj, obj_variant);
}

#[test]
fn large_streams_with_different_interior_bytes_have_distinct_cache_keys() {
    let length = usize::try_from(LARGE_CONTENT_FIXTURE_BYTES).expect("hash budget fits usize") + 1;
    let mut bytes = vec![0u8; length];
    let first = cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, &bytes);
    bytes[length / 4] = 1;
    let second = cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, &bytes);
    assert_ne!(
        first, second,
        "different stream payloads must not share pixels"
    );
}

#[test]
fn an_unchanged_path_serves_cached_pixels_without_reading_the_file() {
    let path = fixtures::write_temp_fixture("seeded-path-cache.stl", &fixtures::binary_stl_cube());
    let metadata = cache::test_support::thumbnail_file_metadata(&path).expect("fixture metadata");
    let spec = ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    };
    let seeded = vec![0xAB_u8; usize::from(spec.size_px).pow(2) * 4];
    thumbnail_file_cache()
        .lock()
        .expect("file cache lock")
        .insert_with_background(
            cache::test_support::thumbnail_file_cache_key(&path, &metadata),
            spec.size_px,
            thumbnail_background_key(spec.background),
            &seeded,
        );

    assert_eq!(
        // The private gate keeps other render jobs from delaying the seeded lookup.
        render_file_worker_with_private_gate(&path, spec, Duration::from_secs(2)),
        ThumbnailAttempt::Bitmap(seeded),
        "an unchanged path must be answered from the path cache, not read and rendered again"
    );
    drop(fs::remove_file(path));
}

#[test]
fn an_identical_copy_serves_content_cached_pixels() {
    let mut bytes = fixtures::binary_stl_cube();
    fixtures::tag_stl_header(&mut bytes, b"OccluView content cache fixture");
    let source = fixtures::write_temp_fixture("content-share-source.stl", &bytes);
    let copy = fixtures::write_temp_fixture("content-share-copy.stl", &bytes);
    let spec = ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    };
    let seeded = vec![0xCD_u8; 64 * 64 * 4];
    thumbnail_file_content_cache()
        .lock()
        .expect("content cache lock")
        .insert_with_background(
            thumbnail_file_content_key(&copy, &bytes),
            spec.size_px,
            thumbnail_background_key(spec.background),
            &seeded,
        );

    assert_eq!(
        // Unique bytes keep this content key independent of other tests' fixtures.
        render_file_worker_with_private_gate(&source, spec, Duration::from_secs(2)),
        ThumbnailAttempt::Bitmap(seeded),
        "an identical copy must be answered from the content cache"
    );
    drop(fs::remove_file(source));
    drop(fs::remove_file(copy));
}

#[test]
fn file_content_cache_key_reuses_identical_copies_and_changes_for_content() {
    let bytes = fixtures::triangle_obj();
    let first = fixtures::write_temp_fixture("content-key-a.obj", bytes);
    let second = fixtures::write_temp_fixture("content-key-b.obj", bytes);
    let changed =
        fixtures::write_temp_fixture("content-key-c.obj", b"v 0 0 0\nv 1 0 0\nv 0 2 0\nf 1 2 3\n");

    let first_key = file_content_key_from_path(&first);
    let second_key = file_content_key_from_path(&second);
    let changed_key = file_content_key_from_path(&changed);

    assert_eq!(first_key, second_key);
    assert_ne!(first_key, changed_key);

    drop(fs::remove_file(first));
    drop(fs::remove_file(second));
    drop(fs::remove_file(changed));
}

#[test]
fn owned_primary_bytes_drive_both_digest_and_parse_after_path_changes() {
    let original = fixtures::binary_stl_cube();
    let mut replacement = original.clone();
    let triangle_count = u32::from_le_bytes(original[80..84].try_into().expect("STL count"));
    for triangle in 0..usize::try_from(triangle_count).expect("triangle count") {
        let triangle_start = 84 + triangle * 50;
        for corner in 0..3 {
            let y = triangle_start + 12 + corner * 12 + 4;
            let value =
                f32::from_le_bytes(replacement[y..y + 4].try_into().expect("vertex coordinate"))
                    * 2.0;
            replacement[y..y + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    assert_eq!(original.len(), replacement.len());
    assert_ne!(original, replacement);

    let source_path = fixtures::write_temp_fixture("owned-source.stl", &original);
    let replacement_path = fixtures::write_temp_fixture("owned-replacement.stl", &replacement);
    let owned = read_opened_file_bytes_with_limit(&source_path, MAX_THUMBNAIL_FILE_BYTES as u64)
        .expect("owned source bytes");
    let source_key = thumbnail_file_content_key(&source_path, owned.file_bytes().as_slice());
    let replacement_key = thumbnail_file_content_key(&replacement_path, &replacement);
    assert_ne!(source_key, replacement_key);

    let parsed_from_owned =
        load_thumbnail_mesh_from_opened_file(&replacement_path, &owned, FormatKind::Stl)
            .expect("parse the original owned bytes despite a changed path");
    let expected_source = load_thumbnail_mesh_from_bytes_kind(FormatKind::Stl, &original)
        .expect("parse source fixture");
    let replacement_mesh = load_thumbnail_mesh_from_bytes_kind(FormatKind::Stl, &replacement)
        .expect("parse replacement fixture");
    assert_eq!(
        parsed_from_owned.bbox().size().to_array(),
        expected_source.bbox().size().to_array(),
        "the parser must consume the bytes that were hashed, not reopen the changed path"
    );
    assert_ne!(
        parsed_from_owned.bbox().size().to_array(),
        replacement_mesh.bbox().size().to_array()
    );

    drop(owned);
    drop(fs::remove_file(source_path));
    drop(fs::remove_file(replacement_path));
}

#[test]
fn companion_only_changes_bypass_primary_content_and_path_pixel_reuse() {
    let unique = fixtures::unique_fixture_id();
    let root = std::env::temp_dir().join(format!("occluview-companion-cache-{unique}"));
    let obj_a = root.join("obj-a");
    let obj_b = root.join("obj-b");
    let ply_a = root.join("ply-a");
    let ply_b = root.join("ply-b");
    let obj_primary = b"mtllib material.mtl\nusemtl Dental\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3/3\n";
    let obj_a_path = fixtures::write_obj_bundle(&obj_a, obj_primary, b"first companion image");
    let obj_b_path = fixtures::write_obj_bundle(&obj_b, obj_primary, b"second companion image");

    let ply_primary = b"ply\nformat ascii 1.0\ncomment TextureFile atlas.png\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty float s\nproperty float t\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 0 1\n1 0 0 1 1\n0 1 0 0 0\n3 0 1 2\n";
    let ply_a_path = fixtures::write_ply_bundle(&ply_a, ply_primary, b"first companion atlas");
    let ply_b_path = fixtures::write_ply_bundle(&ply_b, ply_primary, b"second companion atlas");

    assert_ne!(
        fs::read(obj_a.join("image.png")).expect("first OBJ image bytes"),
        fs::read(obj_b.join("image.png")).expect("second OBJ image bytes")
    );
    assert_ne!(
        fs::read(ply_a.join("atlas.png")).expect("first PLY atlas bytes"),
        fs::read(ply_b.join("atlas.png")).expect("second PLY atlas bytes")
    );
    let obj_path_key_before = cache::test_support::thumbnail_file_cache_key(
        &obj_a_path,
        &cache::test_support::thumbnail_file_metadata(&obj_a_path).expect("OBJ primary metadata"),
    );
    let obj_content_key_before = thumbnail_file_content_key(&obj_a_path, obj_primary);
    fs::write(obj_a.join("image.png"), b"updated companion image")
        .expect("change only the OBJ companion");
    assert_eq!(
        obj_path_key_before,
        cache::test_support::thumbnail_file_cache_key(
            &obj_a_path,
            &cache::test_support::thumbnail_file_metadata(&obj_a_path)
                .expect("unchanged OBJ metadata"),
        )
    );
    assert_eq!(
        obj_content_key_before,
        thumbnail_file_content_key(&obj_a_path, obj_primary)
    );

    let ply_path_key_before = cache::test_support::thumbnail_file_cache_key(
        &ply_a_path,
        &cache::test_support::thumbnail_file_metadata(&ply_a_path).expect("PLY primary metadata"),
    );
    let ply_content_key_before = thumbnail_file_content_key(&ply_a_path, ply_primary);
    fs::write(ply_a.join("atlas.png"), b"updated companion atlas")
        .expect("change only the PLY companion");
    assert_eq!(
        ply_path_key_before,
        cache::test_support::thumbnail_file_cache_key(
            &ply_a_path,
            &cache::test_support::thumbnail_file_metadata(&ply_a_path)
                .expect("unchanged PLY metadata"),
        )
    );
    assert_eq!(
        ply_content_key_before,
        thumbnail_file_content_key(&ply_a_path, ply_primary)
    );
    let obj_kind = probe(Some("obj"), obj_primary).expect("probe actual OBJ kind");
    let ply_kind = probe(Some("ply"), ply_primary).expect("probe actual PLY kind");
    assert_eq!(obj_kind, FormatKind::Obj);
    assert_eq!(ply_kind, FormatKind::Ply);
    assert_eq!(
        thumbnail_file_content_key(&obj_a_path, obj_primary),
        thumbnail_file_content_key(&obj_b_path, obj_primary),
        "primary OBJ bytes alone cannot identify its material texture"
    );
    assert_eq!(
        thumbnail_file_content_key(&ply_a_path, ply_primary),
        thumbnail_file_content_key(&ply_b_path, ply_primary),
        "primary PLY bytes alone cannot identify its atlas"
    );
    assert!(
        !file_thumbnail_can_share_primary_bytes(obj_kind)
            && !file_thumbnail_can_share_primary_bytes(ply_kind),
        "companion-capable formats must skip content/path pixel caches and inflight joins"
    );
    assert!(file_thumbnail_can_share_primary_bytes(FormatKind::Stl));

    drop(fs::remove_dir_all(root));
}

#[test]
fn stream_thumbnail_cache_hits_exact_size_and_downscales_reuse() {
    let mut cache = cache::test_support::ThumbnailStreamCache::default();
    let key = cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, b"v 0 0 0\nf 1 1 1\n");
    let pixels = transparent_edge_pixels_2x2();
    cache.insert(key.clone(), 2, &pixels);
    assert_eq!(cache.get(&key, 2), Some(pixels.clone()));
    assert_eq!(cache.get(&key, 1), Some(transparent_edge_pixels_1x1()));
}

#[test]
fn stream_thumbnail_cache_evicts_oldest_entries_to_stay_bounded() {
    let mut cache = cache::test_support::ThumbnailStreamCache::new(1, 4 * 1024 * 1024);
    let first = cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, b"v 0 0 0\nf 1 1 1\n");
    let second = cache::ThumbnailStreamCacheKey::new(FormatKind::Obj, b"v 0 0 1\nf 1 1 1\n");
    let pixels = vec![1_u8; 16 * 16 * 4];
    cache.insert(first.clone(), 16, &pixels);
    cache.insert(second.clone(), 16, &pixels);
    assert!(cache.get(&first, 16).is_none());
    assert_eq!(cache.get(&second, 16), Some(pixels));
}

#[test]
fn a_scan_that_differs_only_inside_gets_its_own_thumbnail() {
    let triangles = 350_000_u32;
    let first = fixtures::dense_binary_stl_strip(triangles);

    let mut second = first.clone();
    let quarter = 84 + (usize::try_from(triangles).unwrap_or(0) / 4) * 50;
    for triangle in 0..20_000_usize {
        let base = quarter + triangle * 50 + 12;
        if base + 36 > second.len() {
            break;
        }
        for corner in 0..3 {
            let y = base + corner * 12 + 4;
            let lifted =
                f32::from_le_bytes([second[y], second[y + 1], second[y + 2], second[y + 3]]) + 9.0;
            second[y..y + 4].copy_from_slice(&lifted.to_le_bytes());
        }
    }
    assert_ne!(first, second, "the two fixtures must actually differ");

    let spec = ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    };
    let first_path = fixtures::write_temp_fixture("stl", &first);
    let second_path = fixtures::write_temp_fixture("stl", &second);
    let first_key = file_content_key_from_path(&first_path);
    let second_key = file_content_key_from_path(&second_path);
    assert_ne!(
        first_key, second_key,
        "the two scans share a content key, so the second is served the first one's picture"
    );

    let rendered =
        |path: &Path| match try_render_thumbnail_file(path, spec, Duration::from_secs(20)) {
            ThumbnailAttempt::Bitmap(pixels) => pixels,
            ThumbnailAttempt::TransientFailure => Vec::new(),
        };
    let first_pixels = rendered(&first_path);
    let second_pixels = rendered(&second_path);
    assert!(
        !first_pixels.is_empty() && !second_pixels.is_empty(),
        "both fixtures have to render before their pictures can be compared"
    );
    assert_ne!(
        first_pixels, second_pixels,
        "two different scans of the same length shared one picture"
    );
    drop(fs::remove_file(first_path));
    drop(fs::remove_file(second_path));
}

#[test]
fn large_content_keys_track_geometry_across_moments_and_copies() {
    let path = fixtures::write_temp_fixture("large-moments.stl", &fixtures::binary_stl_cube());
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .expect("file");
    let length = LARGE_CONTENT_FIXTURE_BYTES + 1;
    file.set_len(length).expect("large file");
    let morning = file_content_key_from_path(&path);
    file.seek(SeekFrom::Start(length / 4)).expect("interior");
    file.write_all(&[1]).expect("new scan geometry");
    let evening = file_content_key_from_path(&path);
    assert_ne!(
        morning, evening,
        "a later scan must not share an earlier scan's pixels"
    );
    drop(file);
    let copy_path = fixtures::write_temp_fixture("stl", b"");
    fs::copy(&path, &copy_path).expect("copy the large fixture");
    let copied = file_content_key_from_path(&copy_path);
    assert_eq!(
        copied, evening,
        "identical large copies must share one decode"
    );
    drop(fs::remove_file(copy_path));
    drop(fs::remove_file(path));
}

#[test]
fn thumbnail_cache_insert_replaces_the_same_size_and_background() {
    let mut cache = cache::test_support::ThumbnailFileCache::new(4, 4 * 4 * 4);
    let key = ThumbnailFileCacheKey {
        path: PathBuf::from("/tmp/replacement.stl"),
        byte_len: 123,
        modified_nanos: 456,
        fingerprint: [0; 32],
    };
    let first = vec![1_u8; 4 * 4 * 4];
    let second = vec![2_u8; 4 * 4 * 4];
    cache.insert(key.clone(), 4, &first);
    cache.insert(key.clone(), 4, &second);
    assert_eq!(cache.get(&key, 4), Some(second));
}
