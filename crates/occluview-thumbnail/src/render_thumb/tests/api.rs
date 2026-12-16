//! Public thumbnail API tests for formats, placeholders, caching, and errors.

use super::*;

#[test]
fn unsupported_extension_is_a_shell_error() {
    let res = render_thumbnail("xyz", &[0u8; 4], ThumbnailSpec::default());
    assert!(matches!(res, Err(ThumbnailError::Format(_))));
}

#[test]
fn obj_stream_without_extension_reaches_obj_parser() {
    let res = render_thumbnail_bytes(None, b"v not-a-number\n", ThumbnailSpec::default());
    assert!(matches!(
        res,
        Err(ThumbnailError::Format(FormatError::Malformed {
            format,
            ..
        })) if format == "OBJ"
    ));
}

#[test]
fn threemf_stream_is_rejected_before_rendering() {
    let res = render_thumbnail_bytes(
        Some("3mf"),
        &[0x50, 0x4B, 0x03, 0x04],
        ThumbnailSpec::default(),
    );
    assert!(matches!(
        res,
        Err(ThumbnailError::Format(FormatError::Unsupported { .. }))
    ));
}

#[test]
fn invalid_stream_returns_placeholder_without_error() {
    let spec = ThumbnailSpec {
        size_px: 16,
        ..Default::default()
    };
    let pixels = render_thumbnail_or_placeholder(None, b"not a mesh", spec);
    assert_eq!(pixels, placeholder_thumbnail(spec));
}

#[test]
fn valid_stl_stream_renders_mesh_thumbnail_not_placeholder() {
    let spec = ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    };
    let bytes = fixtures::binary_stl_cube();
    let pixels = render_thumbnail_or_placeholder(Some("stl"), &bytes, spec);

    assert_ne!(pixels, placeholder_thumbnail(spec));
    assert_transparent_thumbnail_with_mesh_pixels(&pixels, spec);
}

#[test]
fn valid_colored_ply_stream_renders_mesh_thumbnail_not_placeholder() {
    let spec = ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    };
    let bytes = fixtures::colored_ply_cube();
    let pixels = render_thumbnail_or_placeholder(Some("ply"), bytes, spec);

    assert_ne!(pixels, placeholder_thumbnail(spec));
    assert_transparent_thumbnail_with_mesh_pixels(&pixels, spec);
}

#[test]
fn shell_cache_sizes_render_real_thumbnails_not_placeholders() {
    let stl = fixtures::binary_stl_cube();
    let obj = fixtures::colored_obj_cube().into_bytes();
    let glb = fixtures::one_triangle_glb();
    let cases: [(&str, Option<&str>, &[u8]); 4] = [
        ("stl", Some("stl"), &stl),
        ("ply", Some("ply"), fixtures::colored_ply_cube()),
        ("obj", Some("obj"), &obj),
        ("glb", Some("glb"), &glb),
    ];

    for size_px in [16, 32, 96, 256, 1024] {
        let spec = ThumbnailSpec {
            size_px,
            ..Default::default()
        };
        for (label, extension, bytes) in cases {
            let pixels = render_thumbnail_or_placeholder(extension, bytes, spec);
            assert_ne!(
                pixels,
                placeholder_thumbnail(spec),
                "{label} {size_px}px thumbnail fell back to placeholder"
            );
            assert_transparent_thumbnail_with_mesh_pixels(&pixels, spec);
        }
    }
}

#[test]
fn repeated_file_backed_thumbnail_requests_stay_real_across_shell_sizes() {
    let path = fixtures::write_temp_fixture("stl", &fixtures::binary_stl_cube());

    for size_px in [16, 32, 96, 256, 32, 16] {
        let spec = ThumbnailSpec {
            size_px,
            ..Default::default()
        };
        let pixels = render_thumbnail_file_or_placeholder(&path, spec);
        assert_ne!(
            pixels,
            placeholder_thumbnail(spec),
            "file-backed shell thumbnail should stay real for repeated size {size_px}px"
        );
        assert_transparent_thumbnail_with_mesh_pixels(&pixels, spec);
    }

    let _ = fs::remove_file(path);
}

#[test]
fn uppercase_file_extension_renders_a_real_thumbnail() {
    let path = fixtures::write_temp_fixture("STL", &fixtures::binary_stl_cube());
    let spec = ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    };

    let pixels = render_thumbnail_file_or_placeholder(&path, spec);

    assert_ne!(pixels, placeholder_thumbnail(spec));
    assert_transparent_thumbnail_with_mesh_pixels(&pixels, spec);
    let _ = fs::remove_file(path);
}

#[test]
fn noisy_obj_thumbnail_at_small_shell_size_stays_visible_not_edge_on() {
    let bytes = fixtures::noisy_obj_with_early_faces(128 * 1024);
    let path = fixtures::write_temp_fixture("obj", &bytes);
    let spec = ThumbnailSpec {
        size_px: 96,
        ..Default::default()
    };

    let pixels = render_thumbnail_file_or_placeholder(&path, spec);

    assert_ne!(pixels, placeholder_thumbnail(spec));
    assert_transparent_thumbnail_with_mesh_pixels(&pixels, spec);
    let _ = fs::remove_file(path);
}

#[test]
fn large_stl_file_and_ply_stream_render_through_the_public_thumbnail_entry_points() {
    let spec = ThumbnailSpec {
        size_px: 256,
        ..Default::default()
    };

    let stl_path = fixtures::write_temp_fixture(
        "stl",
        &fixtures::large_binary_stl_tessellated_plane(20 * 1024 * 1024),
    );
    let stl_pixels = render_thumbnail_file_or_placeholder_with_timeout(
        &stl_path,
        spec,
        LARGE_FIXTURE_RENDER_TIMEOUT,
    );
    assert_ne!(stl_pixels, placeholder_thumbnail(spec));
    assert_transparent_thumbnail_with_mesh_pixels(&stl_pixels, spec);
    let _ = fs::remove_file(stl_path);

    let ply_bytes = fixtures::large_binary_ply_point_grid(33 * 1024 * 1024);
    let ply_pixels = render_thumbnail_or_placeholder_with_timeout(
        Some("ply"),
        &ply_bytes,
        spec,
        LARGE_FIXTURE_RENDER_TIMEOUT,
    );
    assert_ne!(ply_pixels, placeholder_thumbnail(spec));
    let has_opaque_pixel = ply_pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0);
    assert!(
        has_opaque_pixel,
        "large PLY stream thumbnail through the public entry point should not be fully transparent"
    );
}

#[test]
fn timed_out_thumbnail_returns_placeholder() {
    let spec = ThumbnailSpec {
        size_px: 16,
        ..Default::default()
    };
    let pixels = render_thumbnail_or_placeholder_with_timeout(
        Some("stl"),
        &fixtures::binary_stl_cube(),
        spec,
        Duration::ZERO,
    );
    assert_eq!(pixels, placeholder_thumbnail(spec));
}

#[test]
fn malformed_stl_returns_format_error_without_panic() {
    let res = render_thumbnail("stl", &[0u8; 10], ThumbnailSpec::default());
    assert!(matches!(res, Err(ThumbnailError::Format(_))));
}

/// A zero-size request must answer rather than divide by zero.
#[test]
fn a_thumbnail_of_no_pixels_is_answered_not_divided_by() {
    let bytes = fixtures::binary_stl_cube();
    let usable = ThumbnailSpec {
        size_px: 64,
        ..Default::default()
    };
    let _ = render_thumbnail_or_placeholder(Some("stl"), &bytes, usable);

    let empty = ThumbnailSpec {
        size_px: 0,
        ..Default::default()
    };
    let pixels = render_thumbnail_or_placeholder(Some("stl"), &bytes, empty);
    assert_eq!(
        pixels.len(),
        4,
        "a zero-size request answers with the one-pixel RGBA minimum"
    );
}
