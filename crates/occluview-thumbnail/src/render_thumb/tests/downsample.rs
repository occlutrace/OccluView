//! Downsampling of the supersampled RGBA8 frame to the requested thumbnail size.

use super::*;

#[test]
fn supersampled_thumbnail_downsample_preserves_transparent_edge_color() {
    let pixels = vec![200, 100, 50, 255, 0, 0, 0, 0, 200, 100, 50, 255, 0, 0, 0, 0];
    let out = rendering::downsample_rgba_alpha_weighted(&pixels, 2, 1);
    assert_eq!(out, vec![200, 100, 50, 127]);
}

#[test]
fn downsampling_a_large_uniform_source_keeps_every_channel_at_max() {
    let out = rendering::downsample_rgba_alpha_weighted(&vec![255u8; 512 * 512 * 4], 512, 1);
    assert_eq!(out, vec![255u8; 4]);
}
