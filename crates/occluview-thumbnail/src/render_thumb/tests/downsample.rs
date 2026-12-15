//! Downsampling of the supersampled RGBA8 frame to the requested thumbnail size.

use super::*;

#[test]
fn supersampled_thumbnail_downsample_preserves_transparent_edge_color() {
    let pixels = transparent_edge_pixels_2x2();
    let out = rendering::downsample_rgba_alpha_weighted(&pixels, 2, 1);
    assert_eq!(out, transparent_edge_pixels_1x1());
}

#[test]
fn downsampling_a_large_uniform_source_keeps_every_channel_at_max() {
    let out = rendering::downsample_rgba_alpha_weighted(&vec![255u8; 512 * 512 * 4], 512, 1);
    assert_eq!(out, vec![255u8; 4]);
}

#[test]
fn non_divisible_sizes_and_upscale_return_source_pixels() {
    let odd = vec![9_u8; 3 * 3 * 4];
    assert_eq!(rendering::downsample_rgba_alpha_weighted(&odd, 3, 2), odd);
    let small = vec![7_u8; 2 * 2 * 4];
    assert_eq!(
        rendering::downsample_rgba_alpha_weighted(&small, 2, 4),
        small
    );
}

#[test]
fn fully_transparent_source_downscales_to_zero_without_dividing_by_zero() {
    let out = rendering::downsample_rgba_alpha_weighted(&[0_u8; 4 * 4 * 4], 4, 1);
    assert_eq!(out, vec![0_u8; 4]);
}

#[test]
fn short_source_buffers_are_returned_unchanged_without_panicking() {
    let short = vec![1_u8; 4];
    assert_eq!(
        rendering::downsample_rgba_alpha_weighted(&short, 2, 1),
        short
    );
    assert_eq!(
        rendering::dilate_sparse_thumbnail_pixels(short.clone(), 2),
        short
    );
}
