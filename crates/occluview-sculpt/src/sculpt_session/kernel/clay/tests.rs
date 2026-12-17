use super::*;

#[test]
fn preserve_skirt_keeps_one_weight_for_a_shorter_rediscovered_path() {
    let mut session = SculptSession::new(
        vec![-2.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.set_preserve_skirt(true);
    let mut weighted = vec![(0, 1.0), (1, 1.0)];
    session.extend_preserve_skirt(&mut weighted, 4.0);
    assert_eq!(weighted.len(), 3, "a group must receive exactly one weight");
    assert_eq!(weighted[0], (0, 1.0));
    assert_eq!(weighted[1], (1, 1.0));
    assert_eq!(weighted[2].0, 2);
    assert!((weighted[2].1 - 20.0 / 27.0).abs() < 1e-12);
}
