//! Cross-crate contact law and texture contracts.

use occluview_contact::{ContactScale, TIGHTNESS};

#[test]
fn the_field_sentinel_is_one_number_in_both_crates() {
    let packed = occluview_contact::pack_field_texels(&[], 16);
    let field = occluview_render::ContactFieldTexels::new(packed.rgba, packed.width, packed.height)
        .unwrap();
    assert_eq!(
        field.rgba,
        occluview_contact::FIELD_FAR_SENTINEL_MM
            .to_le_bytes()
            .to_vec()
    );
}

#[test]
fn the_stop_table_capacity_matches_the_shader_uniform() {
    assert_eq!(
        occluview_contact::MAX_CONTACT_STOPS,
        occluview_render::CONTACT_STOP_CAPACITY
    );
}

#[test]
fn a_reading_outside_the_painted_band_has_no_swatch_to_show() {
    let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    assert!(scale.is_painted(0.0));
    let [red, green, blue, alpha] = scale.color_at(0.0);
    assert_eq!([red, green, blue], [29, 78, 216], "the touch stop");
    assert_eq!(alpha, 255, "and it is fully painted there");
    // Outside the band the surface paints nothing.
    let gap = 0.3;
    assert!(
        !scale.is_painted(gap),
        "a 300 um gap is bare surface under the articulating-paper law"
    );
    assert_eq!(
        scale.color_at(gap),
        [0, 0, 0, 0],
        "an unpainted value carries no colour, which is why the chip must not \
         turn it into a black swatch"
    );
}
