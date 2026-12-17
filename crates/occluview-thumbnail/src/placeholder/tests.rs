use super::*;

fn spec(size: u16) -> ThumbnailSpec {
    ThumbnailSpec {
        size_px: size,
        ..Default::default()
    }
}

fn pixel(pixels: &[u8], size: usize, x: usize, y: usize) -> [u8; 4] {
    let idx = (y * size + x) * 4;
    [
        pixels[idx],
        pixels[idx + 1],
        pixels[idx + 2],
        pixels[idx + 3],
    ]
}

#[test]
fn placeholder_has_requested_rgba_size() {
    assert_eq!(placeholder_thumbnail(spec(16)).len(), 16 * 16 * 4);
    assert_eq!(
        placeholder_thumbnail_kind(spec(24), PlaceholderKind::Corrupt).len(),
        24 * 24 * 4
    );
}

#[test]
fn plain_and_corrupt_are_deterministic() {
    for kind in [PlaceholderKind::Plain, PlaceholderKind::Corrupt] {
        let a = placeholder_thumbnail_kind(spec(48), kind);
        let b = placeholder_thumbnail_kind(spec(48), kind);
        assert_eq!(a, b, "{kind:?} placeholder is not deterministic");
    }
}

#[test]
fn background_is_transparent_and_cube_body_is_opaque() {
    let size = 64usize;
    let pixels = placeholder_thumbnail(spec(size as u16));
    for (x, y) in [(0, 0), (size - 1, 0), (0, size - 1), (size - 1, size - 1)] {
        assert_eq!(
            pixel(&pixels, size, x, y)[3],
            0,
            "corner ({x},{y}) should be transparent background"
        );
    }
    assert_eq!(pixel(&pixels, size, size / 2, size / 2)[3], 255);
}

#[test]
fn cube_shows_three_distinct_shaded_faces() {
    let size = 128usize;
    let pixels = placeholder_thumbnail(spec(size as u16));
    let top = pixel(&pixels, size, size / 2, size * 5 / 16);
    let right = pixel(&pixels, size, size * 10 / 16, size * 9 / 16);
    let left = pixel(&pixels, size, size * 6 / 16, size * 9 / 16);
    for sample in [top, right, left] {
        assert_eq!(sample[3], 255, "face sample should be opaque");
    }
    assert!(
        top[0] > right[0] && right[0] > left[0],
        "expected top>right>left shading, got top={top:?} right={right:?} left={left:?}"
    );
}

#[test]
fn corrupt_differs_from_plain_only_by_the_badge() {
    let size = 128usize;
    let plain = placeholder_thumbnail_kind(spec(size as u16), PlaceholderKind::Plain);
    let corrupt = placeholder_thumbnail_kind(spec(size as u16), PlaceholderKind::Corrupt);
    assert_ne!(plain, corrupt, "corrupt badge should change the image");

    let mut diffs = 0usize;
    for y in 0..size {
        for x in 0..size {
            if pixel(&plain, size, x, y) != pixel(&corrupt, size, x, y) {
                diffs += 1;
                assert!(
                    x > size / 2 && y > size / 2,
                    "unexpected diff outside badge at ({x},{y})"
                );
            }
        }
    }
    assert!(diffs > 0, "corrupt badge produced no visible difference");
}

#[test]
fn placeholder_does_not_look_like_a_blue_rendered_cube() {
    let pixels = placeholder_thumbnail(spec(32));
    let saturated_blue_pixels = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .filter(|px| px[2] > px[0].saturating_add(45) && px[2] > px[1].saturating_add(25))
        .count();
    assert_eq!(saturated_blue_pixels, 0);
}

#[test]
fn tiny_sizes_still_produce_a_visible_body() {
    for size in [1u16, 2, 4, 8] {
        let pixels = placeholder_thumbnail(spec(size));
        assert_eq!(pixels.len(), usize::from(size) * usize::from(size) * 4);
        let any_opaque = pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0);
        assert!(any_opaque, "size {size} placeholder rendered nothing");
    }
}

#[test]
fn zero_size_placeholder_clamps_to_one_pixel() {
    for kind in [PlaceholderKind::Plain, PlaceholderKind::Corrupt] {
        let pixels = placeholder_thumbnail_kind(spec(0), kind);
        assert_eq!(pixels.len(), 4, "{kind:?} placeholder size");
        assert!(pixels[3] > 0, "{kind:?} placeholder rendered nothing");
    }
}
