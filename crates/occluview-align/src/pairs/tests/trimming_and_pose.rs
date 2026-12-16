//! Outlier trimming, reflection refusal, overlap guard and file-origin invariance.

use glam::{DMat3, DQuat, DVec3};

use crate::Rigid;
use crate::pairs::{FitBounds, FitRejection, fit_pairs};

use super::{centre, fit, pose, posed, spread};

#[test]
fn one_bad_pair_is_rejected_and_the_rest_still_fit() {
    let mut moving = spread();
    moving.push(DVec3::new(3.0, 3.0, 3.0));
    let mut fixed = posed(&moving);
    let last = fixed.len() - 1;
    fixed[last] += DVec3::new(12.0, -9.0, 7.0);

    let fit = fit(&moving, &fixed, None, 40.0).unwrap();
    assert_eq!(fit.rejected, vec![u32::try_from(last).unwrap()]);
    let error = (fit.rigid.apply(moving[0]) - pose().apply(moving[0])).length();
    assert!(error < 1e-6, "the outlier leaked into the fit: {error}");
}

#[test]
fn a_clean_fit_rejects_nothing_even_at_floating_point_noise() {
    let moving = spread();
    let fixed = posed(&moving);
    let fit = fit(&moving, &fixed, None, 40.0).unwrap();
    assert!(
        fit.rejected.is_empty(),
        "residual noise must not look like an outlier: {:?}",
        fit.rejected
    );
}

#[test]
fn a_reflection_is_never_returned() {
    let moving = spread();
    let mirrored: Vec<DVec3> = moving
        .iter()
        .map(|point| DVec3::new(-point.x, point.y, point.z))
        .collect();
    let fit = fit(&moving, &mirrored, None, 40.0)
        .expect("four non-collinear mirrored pairs are still fitted");
    let basis = DMat3::from_quat(fit.rigid.rotation);
    assert!(
        basis.determinant() > 0.0,
        "a reflection escaped the fit: {}",
        basis.determinant()
    );
}

#[test]
fn a_fit_that_throws_the_scan_clear_of_its_partner_is_refused() {
    let moving = spread();
    let fixed: Vec<DVec3> = moving
        .iter()
        .map(|&point| point + DVec3::new(300.0, 0.0, 0.0))
        .collect();
    let bounds = FitBounds {
        moving_center: centre(&moving),
        moving_extent: 40.0,
        fixed_center: centre(&moving),
        fixed_extent: 40.0,
    };

    let outcome = fit_pairs(&moving, &fixed, None, &bounds);

    match outcome {
        Err(FitRejection::Apart {
            separation,
            allowed,
        }) => assert!(separation > allowed, "{separation} should exceed {allowed}"),
        other => panic!("expected Apart, got {other:?}"),
    }
}

#[test]
fn turning_a_scan_over_where_it_stands_is_not_a_runaway() {
    const EXTENT: f64 = 88.23;
    let content = DVec3::new(3.0, -17.51, 68.53);
    let axis = content.cross(DVec3::X).normalize();
    let over = DQuat::from_axis_angle(axis, std::f64::consts::PI);
    let landing = content + DVec3::new(2.0, 1.0, 0.5);
    let truth = Rigid::new(over, landing - over * content);

    let moving: Vec<DVec3> = spread().iter().map(|point| *point + content).collect();
    let fixed: Vec<DVec3> = moving.iter().map(|point| truth.apply(*point)).collect();
    let bounds = FitBounds {
        moving_center: content,
        moving_extent: EXTENT,
        fixed_center: landing,
        fixed_extent: EXTENT,
    };

    let outcome = fit_pairs(&moving, &fixed, None, &bounds);

    let travelled = (truth.apply(content) - content).length();
    assert!(
        travelled < 3.0,
        "the scan should barely move, got {travelled}"
    );
    assert!(
        outcome.is_ok(),
        "the scan travels {travelled:.1} mm and lands on its partner, \
         yet the fit was refused: {outcome:?}"
    );
}

#[test]
fn where_the_file_puts_its_zero_does_not_change_the_verdict() {
    const EXTENT: f64 = 88.23;
    let moving = spread();
    let fixed = posed(&moving);

    for zero in [0.0, 70.0, 400.0, 2000.0] {
        let elsewhere = DVec3::new(3.0, -17.51, 68.53).normalize_or_zero() * zero;
        let shifted: Vec<DVec3> = moving.iter().map(|point| *point + elsewhere).collect();
        let bounds = FitBounds {
            moving_center: centre(&shifted),
            moving_extent: EXTENT,
            fixed_center: centre(&fixed),
            fixed_extent: EXTENT,
        };

        let outcome = fit_pairs(&shifted, &fixed, None, &bounds);

        assert!(
            outcome.is_ok(),
            "the same registration was refused with the file's zero {zero} mm away: {outcome:?}"
        );
    }
}
