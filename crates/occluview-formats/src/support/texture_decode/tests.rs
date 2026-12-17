use super::*;

fn over_wide_png(width: u32) -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut bytes = Vec::new();
    let row = vec![0_u8; width as usize];
    let encoded = image::codecs::png::PngEncoder::new(&mut bytes).write_image(
        &row,
        width,
        1,
        image::ExtendedColorType::L8,
    );
    assert!(encoded.is_ok(), "fixture encode failed: {encoded:?}");
    bytes
}

#[test]
fn a_header_claiming_more_than_the_pixel_limit_is_refused_before_decoding() {
    let bomb = over_wide_png(MAX_TEXTURE_DIMENSION_PX + 808);
    assert!(
        bomb.len() < 4096,
        "the fixture must stay small to be a bomb at all: {} bytes",
        bomb.len()
    );

    let decoded = decode_embedded_raster(&bomb, "test");
    let Err(FormatError::Malformed { reason, .. }) = decoded else {
        unreachable!("an over-wide texture must be rejected, got {decoded:?}");
    };
    assert!(
        reason.contains("decode failed"),
        "rejection should come from the bounded decoder, not from a \
         post-decode dimension check: {reason}"
    );
}

#[test]
fn a_texture_inside_the_limits_still_decodes() {
    let ordinary = over_wide_png(64);
    let decoded = decode_embedded_raster(&ordinary, "test");
    assert!(decoded.is_ok(), "a 64x1 texture should decode: {decoded:?}");
}

#[test]
fn the_edge_and_byte_limits_bound_the_same_decoded_surface() {
    assert!(validate_texture_dimensions(4_096, 4_096, "test").is_ok());
    assert!(validate_texture_dimensions(8_192, 8_192, "test").is_ok());
    assert_eq!(
        u64::from(MAX_TEXTURE_DIMENSION_PX) * u64::from(MAX_TEXTURE_DIMENSION_PX) * 4,
        MAX_TEXTURE_RGBA_BYTES
    );
    assert!(validate_texture_dimensions(8_192, 4_096, "test").is_ok());
    assert!(validate_texture_dimensions(0, 256, "test").is_err());
}

#[test]
fn dimensions_reject_a_single_axis_over_the_strict_limit() {
    assert!(validate_texture_dimensions(MAX_TEXTURE_DIMENSION_PX + 1, 1, "test").is_err());
    assert!(validate_texture_dimensions(1, MAX_TEXTURE_DIMENSION_PX + 1, "test").is_err());
}
