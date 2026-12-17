#![allow(
    clippy::float_cmp,
    reason = "contact law tests compare exact stop and color values"
)]

use super::*;

static SEVENTEEN_STOPS: ContactLaw = ContactLaw {
    id: "seventeen-stop-test-law",
    paint_far_mm: 0.2,
    far_fade_mm: 0.0,
    load_mm: 0.5,
    stops: &[
        (0.0, [255, 255, 255]),
        (-0.01, [240, 240, 240]),
        (-0.02, [225, 225, 225]),
        (-0.03, [210, 210, 210]),
        (-0.04, [195, 195, 195]),
        (-0.05, [180, 180, 180]),
        (-0.06, [165, 165, 165]),
        (-0.07, [150, 150, 150]),
        (-0.08, [135, 135, 135]),
        (-0.09, [120, 120, 120]),
        (-0.10, [105, 105, 105]),
        (-0.11, [90, 90, 90]),
        (-0.12, [75, 75, 75]),
        (-0.13, [60, 60, 60]),
        (-0.14, [45, 45, 45]),
        (-0.15, [30, 30, 30]),
        (-0.16, [255, 0, 255]),
    ],
    oklab: OnceLock::new(),
};

#[test]
fn stops_past_the_payload_cap_are_clamped_identically() {
    let scale = ContactScale::new(&SEVENTEEN_STOPS, SEVENTEEN_STOPS.load_mm);
    let table = scale.stop_table();
    assert_eq!(
        scale.color_at(-0.16),
        scale.color_at(f64::from(table.stops[15][0]))
    );
    assert_eq!(scale.stop_mm(17), scale.stop_mm(16));
}
