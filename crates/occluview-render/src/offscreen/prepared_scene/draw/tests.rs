use super::uses_blended_pass;

#[test]
fn opacity_at_the_blend_threshold_stays_opaque() {
    assert!(!uses_blended_pass(0.999));
    assert!(uses_blended_pass(0.999_f32.next_down()));
}
