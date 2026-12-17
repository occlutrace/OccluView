use super::*;
use occluview_contact::TIGHTNESS;

#[test]
fn readout_accent_is_absent_at_the_unpainted_far_edge() {
    let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    let far = TIGHTNESS.paint_far_mm;
    assert_eq!(
        scale.color_at(far)[3],
        0,
        "fixture: zero ramp alpha at the far edge"
    );
    assert!(
        readout_accent(scale, far).is_none(),
        "a value with zero ramp opacity must not paint a black swatch"
    );
}
