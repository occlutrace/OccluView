#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::float_cmp,
    reason = "Scale bar tests compare exact lengths and unwrap fixed valid fixtures."
)]
use super::*;

#[test]
fn a_closer_view_puts_fewer_millimetres_in_the_bar() {
    let wide = ScaleBar::for_mm_per_px(80.0 / 512.0).expect("a wide view");
    let close = ScaleBar::for_mm_per_px(8.0 / 512.0).expect("the same view, zoomed in");
    assert!(
        close.length_mm < wide.length_mm,
        "zooming in by ten did not shorten the bar: {} then {}",
        wide.length_mm,
        close.length_mm
    );
    for bar in [wide, close] {
        assert!(
            bar.width_px > 0.0 && bar.width_px.is_finite(),
            "a bar has to be drawable: {bar:?}"
        );
    }
}

#[test]
fn picks_readable_bar_for_typical_arch_width() {
    let bar = ScaleBar::for_mm_per_px(80.0 / 512.0).unwrap();

    assert_eq!(bar.length_mm, 20.0);
    assert!((bar.width_px - 128.0).abs() < 0.01);
    assert_eq!(
        bar.label(UnitDisplay::Millimeters, NumberFormat::for_tag("en"), "mm"),
        "20 mm"
    );
    assert_eq!(
        bar.label(UnitDisplay::Inches, NumberFormat::for_tag("en"), "in"),
        "0.79 in"
    );
}

#[test]
fn returns_none_for_invalid_dimensions() {
    assert!(ScaleBar::for_mm_per_px(0.0).is_none());
    assert!(ScaleBar::for_mm_per_px(-1.0).is_none());
    assert!(ScaleBar::for_mm_per_px(f32::NEG_INFINITY).is_none());
    assert!(ScaleBar::for_mm_per_px(f32::INFINITY).is_none());
    assert!(ScaleBar::for_mm_per_px(f32::NAN).is_none());
}

#[test]
fn keeps_small_scenes_in_millimeters() {
    let bar = ScaleBar::for_mm_per_px(4.0 / 512.0).unwrap();

    assert_eq!(bar.length_mm, 1.0);
    assert!((bar.width_px - 128.0).abs() < 0.01);
    assert_eq!(
        bar.label(UnitDisplay::Millimeters, NumberFormat::for_tag("en"), "mm"),
        "1 mm"
    );
}

#[test]
fn zoomed_scale_bar_keeps_nonzero_lengths_in_both_units_and_locales() {
    let bar = ScaleBar::for_mm_per_px(0.5 / 512.0).expect("close view");
    assert_eq!(bar.length_mm, 0.1);
    for (tag, mm_suffix, inch_suffix, mm, inches) in [
        ("en", "mm", "in", "0.1 mm", "0.004 in"),
        ("de", "mm", "in", "0,1 mm", "0,004 in"),
        ("ru", "мм", "дюйм", "0,1 мм", "0,004 дюйм"),
    ] {
        assert_eq!(
            bar.label(
                UnitDisplay::Millimeters,
                NumberFormat::for_tag(tag),
                mm_suffix
            ),
            mm
        );
        assert_eq!(
            bar.label(UnitDisplay::Inches, NumberFormat::for_tag(tag), inch_suffix),
            inches
        );
    }
}

#[test]
fn rounds_large_scenes_to_nice_lengths() {
    let bar = ScaleBar::for_mm_per_px(500.0 / 512.0).unwrap();

    assert_eq!(bar.length_mm, 100.0);
    assert!((bar.width_px - 102.4).abs() < 0.01);
    assert_eq!(
        bar.label(UnitDisplay::Millimeters, NumberFormat::for_tag("en"), "mm"),
        "100 mm"
    );
}
