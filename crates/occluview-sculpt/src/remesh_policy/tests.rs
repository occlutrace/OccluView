use super::RemeshPolicy;

#[test]
fn invalid_policy_factors_refuse_split_and_collapse() {
    let mut policy = RemeshPolicy::standard();
    policy.target_fraction_of_radius = f64::NAN;
    assert_eq!(policy.target_for_radius(2.0), None);

    let mut policy = RemeshPolicy::standard();
    policy.split_hysteresis = f64::NAN;
    assert!(!policy.should_split(10.0, 1.0));
    policy.split_hysteresis = -1.0;
    assert!(!policy.should_split(10.0, 1.0));

    let mut policy = RemeshPolicy::standard();
    policy.collapse_hysteresis = f64::NAN;
    assert_eq!(policy.collapse_threshold(1.0), 0.0);
    policy.collapse_hysteresis = f64::INFINITY;
    assert_eq!(policy.collapse_threshold(1.0), 0.0);
    policy.collapse_hysteresis = -1.0;
    assert_eq!(policy.collapse_threshold(-1.0), 0.0);
    let mut policy = RemeshPolicy::standard();
    policy.collapse_hysteresis = 0.8;
    assert_eq!(policy.collapse_threshold(-1.0), 0.0);
    assert_eq!(policy.collapse_threshold(f64::INFINITY), 0.0);
}
