//! Tests for contact field texture packing.

#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use super::*;
use crate::MAX_RENDER_TEXTURE_DIMENSION;

#[test]
fn packed_contact_fields_respect_both_device_dimensions() {
    for limit in [1_u32, 2, 64] {
        for count in 1..=limit * limit {
            let width = contact_field_width(count as usize, limit).expect("field fits");
            assert!(
                width <= limit,
                "{count} texels: width {width} exceeds {limit}"
            );
            assert!(
                count.div_ceil(width) <= limit,
                "{count} texels exceed row limit"
            );
        }
        assert!(contact_field_width((limit * limit + 1) as usize, limit).is_none());
    }
    assert_eq!(
        contact_field_width(1, 0),
        None,
        "a zero limit cannot pack a texel"
    );
}

/// A scan too large for the preferred row width widens its rows within the device limit.
#[test]
fn a_large_field_widens_its_rows_instead_of_overflowing_the_texture_limit() {
    let limit = MAX_RENDER_TEXTURE_DIMENSION;

    assert_eq!(
        contact_field_width(1_115_757, limit),
        Some(CONTACT_FIELD_TEXTURE_WIDTH)
    );
    assert_eq!(contact_field_width(300, limit), Some(300));

    let huge = usize::try_from(limit).expect("limit fits usize") * 1024 + 1;
    let width = contact_field_width(huge, limit).expect("still packable");
    let rows = u32::try_from(huge).expect("fits").div_ceil(width);
    assert!(
        rows <= limit,
        "a {huge}-vertex field packed {width} wide is {rows} rows, over the {limit} limit"
    );
    assert!(width > CONTACT_FIELD_TEXTURE_WIDTH);

    assert_eq!(contact_field_width(usize::MAX, limit), None);
    assert_eq!(contact_field_width(0, limit), None);
}
