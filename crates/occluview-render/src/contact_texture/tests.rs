#![allow(
    clippy::expect_used,
    clippy::float_cmp,
    reason = "contact texture tests compare exact texel values and sentinels"
)]

use super::*;

#[test]
fn a_packed_value_survives_the_byte_pattern_round_trip() {
    let values = [
        -0.22_f32,
        0.0,
        0.015,
        FIELD_FAR_SENTINEL_MM,
        f32::MIN,
        f32::MAX,
    ];
    let field = ContactFieldTexels::from_values(&values, 16).expect("a packed field");

    assert_eq!((field.width, field.height), (6, 1));
    for (index, expected) in values.iter().enumerate() {
        let at = index * 4;
        let bytes = &field.rgba[at..at + 4];
        let decoded = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        assert_eq!(
            decoded.to_bits(),
            expected.to_bits(),
            "texel {index} must decode to the exact value it was packed from"
        );
    }
}

#[test]
fn a_ragged_last_row_is_padded_with_the_sentinel() {
    let field = ContactFieldTexels::from_values(&[-0.1, -0.2, -0.3, -0.4, -0.5], 4)
        .expect("a packed field");

    assert_eq!((field.width, field.height), (4, 2));
    assert_eq!(field.rgba.len(), 8 * 4);
    for index in 5..8 {
        let at = index * 4;
        let decoded = f32::from_le_bytes([
            field.rgba[at],
            field.rgba[at + 1],
            field.rgba[at + 2],
            field.rgba[at + 3],
        ]);
        assert_eq!(decoded, FIELD_FAR_SENTINEL_MM, "texel {index} is padding");
    }
}

#[test]
fn a_non_finite_field_value_is_packed_as_the_far_sentinel() {
    let field = ContactFieldTexels::from_values(&[f32::INFINITY, f32::NAN, 0.02], 3)
        .expect("a packed field");

    for index in [0usize, 1] {
        let at = index * 4;
        let decoded = f32::from_le_bytes([
            field.rgba[at],
            field.rgba[at + 1],
            field.rgba[at + 2],
            field.rgba[at + 3],
        ]);
        assert_eq!(decoded, FIELD_FAR_SENTINEL_MM);
    }
}

#[test]
fn a_field_that_does_not_match_its_dimensions_is_refused() {
    assert!(ContactFieldTexels::new(vec![0; 7], 2, 1).is_none());
    assert!(ContactFieldTexels::new(vec![0; 8], 2, 1).is_some());
    assert!(ContactFieldTexels::new(Vec::new(), 0, 1).is_none());
    assert!(ContactFieldTexels::from_values(&[], 4).is_none());
    assert!(ContactFieldTexels::new(Vec::new(), 1, 0).is_none());
    assert!(ContactFieldTexels::from_values(&[0.5; 4], 0).is_none());
}

#[test]
fn a_field_whose_byte_count_overflows_is_refused() {
    assert!(ContactFieldTexels::new(Vec::new(), u32::MAX, u32::MAX).is_none());
}

#[test]
fn the_sentinel_lies_past_every_law_paint_gate() {
    for law in [&occluview_contact::TIGHTNESS, &occluview_contact::CLINICAL] {
        assert!(
            f64::from(FIELD_FAR_SENTINEL_MM) > law.paint_far_mm,
            "{} paints to {} mm, at or past the {} mm sentinel",
            law.id,
            law.paint_far_mm,
            FIELD_FAR_SENTINEL_MM
        );
    }
}

#[test]
fn the_far_sentinel_matches_the_contact_crate() {
    assert_eq!(
        FIELD_FAR_SENTINEL_MM.to_bits(),
        occluview_contact::FIELD_FAR_SENTINEL_MM.to_bits()
    );
}

#[test]
fn packing_agrees_with_the_contact_crate() {
    let values = [-0.22, 0.015, f32::NAN, FIELD_FAR_SENTINEL_MM, -0.30];
    let field = ContactFieldTexels::from_values(&values, 3).expect("a packed field");
    let expected = occluview_contact::pack_field_texels(&values, 3);

    assert_eq!(field.width, expected.width);
    assert_eq!(field.height, expected.height);
    assert_eq!(field.rgba, expected.rgba);
}
