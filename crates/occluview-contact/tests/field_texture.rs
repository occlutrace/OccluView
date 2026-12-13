//! Packing the field for the GPU. Values round-trip bit for bit; a non-finite
//! value becomes [`FIELD_FAR_SENTINEL_MM`].

#![allow(
    clippy::unwrap_used,
    clippy::float_cmp,
    clippy::assertions_on_constants
)]

use occluview_contact::{pack_field_texels, FIELD_FAR_SENTINEL_MM, NO_CONTACT_MM};

/// Finite readings round-trip; non-finite ones become the far sentinel.
#[test]
fn every_measured_value_survives_the_round_trip() {
    let values = [
        0.0_f32,
        -0.25,
        0.1,
        -0.6,
        FIELD_FAR_SENTINEL_MM,
        -0.001,
        1.5,
        NO_CONTACT_MM,
        f32::NAN,
        f32::NEG_INFINITY,
        -0.000_5,
    ];
    let packed = pack_field_texels(&values, 4);
    assert_eq!(packed.width, 4);
    assert_eq!(packed.height, 3);
    assert_eq!(packed.rgba.len(), 4 * 4 * 3);
    assert!(
        usize::try_from(packed.width * packed.height).unwrap() >= values.len(),
        "the texture has to hold every value"
    );

    for (texel, expected) in values.iter().enumerate() {
        let decoded = decode(&packed.rgba, texel);
        let want = if expected.is_finite() {
            *expected
        } else {
            FIELD_FAR_SENTINEL_MM
        };
        assert_eq!(
            decoded.to_bits(),
            want.to_bits(),
            "texel {texel} decoded as {decoded}, not {want}"
        );
    }

    // Padding texels stay harmless if the vertex stage reads past the end.
    for texel in values.len()..usize::try_from(packed.width * packed.height).unwrap() {
        assert_eq!(decode(&packed.rgba, texel), FIELD_FAR_SENTINEL_MM);
    }
}

#[test]
fn the_row_length_never_widens_past_the_value_count() {
    let values = vec![0.0_f32; 6];
    let packed = pack_field_texels(&values, 4096);
    assert_eq!(packed.width, 6, "six values do not need a 4096-wide row");
    assert_eq!(packed.height, 1);

    let narrow = pack_field_texels(&values, 2);
    assert_eq!(narrow.width, 2);
    assert_eq!(narrow.height, 3);
    assert_eq!(narrow.rgba.len(), 2 * 3 * 4);

    let one = pack_field_texels(&values, 0);
    assert_eq!(one.width, 1, "a zero row length is still a valid texture");
    assert_eq!(one.height, 6);
}

#[test]
fn an_empty_field_packs_one_sentinel_texel() {
    let packed = pack_field_texels(&[], 4096);
    assert_eq!(packed.width, 1);
    assert_eq!(packed.height, 1);
    assert_eq!(packed.rgba.len(), 4);
    assert_eq!(decode(&packed.rgba, 0), FIELD_FAR_SENTINEL_MM);
}

#[test]
fn the_sentinel_stays_outside_every_law_paint_range() {
    assert!(FIELD_FAR_SENTINEL_MM.is_finite());
    for law in [&occluview_contact::TIGHTNESS, &occluview_contact::CLINICAL] {
        let scale = occluview_contact::ContactScale::new(law, law.load_mm);
        assert_eq!(
            scale.color_at(f64::from(FIELD_FAR_SENTINEL_MM)),
            [0, 0, 0, 0],
            "{} must leave the sentinel unpainted",
            law.id
        );
    }
    for law in [&occluview_contact::TIGHTNESS, &occluview_contact::CLINICAL] {
        assert!(
            law.stops.iter().all(|(mm, _)| f64::from(FIELD_FAR_SENTINEL_MM) > *mm),
            "{} has a stop at or beyond the sentinel",
            law.id
        );
    }
}

#[test]
fn a_texel_is_the_little_endian_f32_bit_pattern() {
    let packed = pack_field_texels(&[-0.25_f32], 1);
    assert_eq!(packed.rgba.len(), 4);
    assert_eq!(packed.rgba, (-0.25_f32).to_le_bytes().to_vec());
}

fn decode(rgba: &[u8], texel: usize) -> f32 {
    let offset = texel * 4;
    let bytes = [
        rgba[offset],
        rgba[offset + 1],
        rgba[offset + 2],
        rgba[offset + 3],
    ];
    f32::from_le_bytes(bytes)
}
