use super::{create_top_down_bgra_dib, pixels_to_hbitmap};

#[test]
fn pixel_counts_that_overflow_are_rejected() {
    assert!(pixels_to_hbitmap(&[], u32::MAX, u32::MAX).is_err());
    assert!(create_top_down_bgra_dib(u32::MAX, u32::MAX, &[]).is_err());
}

#[test]
fn pixel_buffer_that_does_not_match_the_dimensions_is_rejected() {
    assert!(pixels_to_hbitmap(&[0_u8; 15], 2, 2).is_err());
    assert!(create_top_down_bgra_dib(2, 2, &[0_u8; 15]).is_err());
}

#[test]
fn zero_width_or_height_is_rejected() {
    assert!(pixels_to_hbitmap(&[], 0, 4).is_err());
    assert!(pixels_to_hbitmap(&[], 4, 0).is_err());
    assert!(create_top_down_bgra_dib(0, 4, &[]).is_err());
    assert!(create_top_down_bgra_dib(4, 0, &[]).is_err());
}
