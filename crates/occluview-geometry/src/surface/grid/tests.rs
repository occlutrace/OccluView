use super::*;

#[test]
fn grid_dims_treats_negative_and_non_finite_extent_lanes_as_zero_span() {
    assert_eq!(grid_dims(DVec3::new(2.0, -3.0, f64::NAN), 1.0), [3, 1, 1]);
    assert_eq!(
        grid_dims(DVec3::new(f64::INFINITY, 0.0, 0.0), 1.0),
        [1, 1, 1]
    );
}

#[test]
fn sweep_propagates_chessboard_distance_and_saturates_at_255() {
    let control = GeometryControl::unlimited();

    let mut line = [u8::MAX, 0, u8::MAX, u8::MAX, u8::MAX];
    sweep([5, 1, 1], &mut line, true, &control).unwrap();
    sweep([5, 1, 1], &mut line, false, &control).unwrap();
    assert_eq!(line, [1, 0, 1, 2, 3]);

    let mut long = [u8::MAX; 300];
    long[0] = 0;
    sweep([300, 1, 1], &mut long, true, &control).unwrap();
    assert_eq!(long[254], 254);
    assert_eq!(long[255], 255);
    assert_eq!(long[299], 255);
}
