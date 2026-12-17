use super::*;

#[test]
fn brush_mode_wire_discriminants_round_trip() {
    for mode in [
        BrushMode::Deposit,
        BrushMode::Erode,
        BrushMode::Smooth,
        BrushMode::Flatten,
        BrushMode::Relax,
    ] {
        assert_eq!(BrushMode::from_u32(mode as u32), Some(mode));
    }
    assert_eq!(BrushMode::from_u32(5), None);
}

#[test]
fn brush_mode_discriminants_match_the_wire_contract() {
    assert_eq!(BrushMode::Deposit as u32, 0);
    assert_eq!(BrushMode::Erode as u32, 1);
    assert_eq!(BrushMode::Smooth as u32, 2);
    assert_eq!(BrushMode::Flatten as u32, 3);
    assert_eq!(BrushMode::Relax as u32, 4);
}
