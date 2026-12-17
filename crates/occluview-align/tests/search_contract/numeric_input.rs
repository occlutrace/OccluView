//! Non-finite input and cancellation gates for the align search.

use super::*;

use glam::DAffine3;
use occluview_align::{AlignmentInputError, InputField};

#[test]
fn alignment_input_error_is_a_standard_error_with_field_and_index() {
    let error = AlignmentInputError::NonFinite {
        field: InputField::SeedRotation,
        index: 2,
    };
    let message = error.to_string();
    assert!(message.contains("SeedRotation"), "{message}");
    assert!(message.contains('2'), "{message}");
    let standard: &dyn std::error::Error = &error;
    assert_eq!(standard.to_string(), message);
}

fn assert_nonfinite_affines_are_rejected(empty: Soup<'_>, bad: f64) {
    for side in 0..2 {
        for scalar in 0..12 {
            let mut a = DAffine3::IDENTITY.to_cols_array();
            a[scalar] = bad;
            let mut i = input(empty, empty);
            if side == 0 {
                i.moving.world_from_local = DAffine3::from_cols_array(&a);
            } else {
                i.fixed.world_from_local = DAffine3::from_cols_array(&a);
            }
            assert_eq!(
                search_alignment(&i, &SearchSettings::default(), &SearchControl::default()),
                Err(AlignmentInputError::NonFinite {
                    field: if side == 0 {
                        InputField::MovingAffine
                    } else {
                        InputField::FixedAffine
                    },
                    index: scalar
                })
            );
        }
    }
}

fn assert_nonfinite_seeds_are_rejected(empty: Soup<'_>, bad: f64) {
    for scalar in 0..7 {
        let mut seed = Rigid::IDENTITY;
        if scalar < 4 {
            let mut q = [0., 0., 0., 1.];
            q[scalar] = bad;
            seed.rotation = DQuat::from_array(q);
        } else {
            seed.translation[scalar - 4] = bad;
        }
        let seeds = [seed];
        let mut i = input(empty, empty);
        i.seeds = &seeds;
        assert_eq!(
            search_alignment(&i, &SearchSettings::default(), &SearchControl::default()),
            Err(AlignmentInputError::NonFinite {
                field: if scalar < 4 {
                    InputField::SeedRotation
                } else {
                    InputField::SeedTranslation
                },
                index: if scalar < 4 { scalar } else { scalar - 4 }
            })
        );
    }
}

fn assert_nonfinite_landmarks_are_rejected(empty: Soup<'_>, bad: f64) {
    for scalar in 0..12 {
        let mut pair = PointPair {
            moving_local: DVec3::ZERO,
            fixed_local: DVec3::ZERO,
            normals_local: Some([DVec3::Z; 2]),
        };
        let field = match scalar {
            0..=2 => {
                pair.moving_local[scalar] = bad;
                InputField::LandmarkMoving
            }
            3..=5 => {
                pair.fixed_local[scalar - 3] = bad;
                InputField::LandmarkFixed
            }
            _ => {
                let mut n = [DVec3::Z; 2];
                n[(scalar - 6) / 3][(scalar - 6) % 3] = bad;
                pair.normals_local = Some(n);
                InputField::LandmarkNormals
            }
        };
        let pairs = [pair];
        let mut i = input(empty, empty);
        i.landmarks = &pairs;
        assert_eq!(
            search_alignment(&i, &SearchSettings::default(), &SearchControl::default()),
            Err(AlignmentInputError::NonFinite {
                field,
                index: if scalar < 3 {
                    scalar
                } else if scalar < 6 {
                    scalar - 3
                } else {
                    scalar - 6
                }
            })
        );
    }
}

fn assert_cancelled_and_degenerate_searches_are_well_formed(empty: Soup<'_>) {
    let c = SearchControl::default();
    c.cancel();
    let r = search_alignment(&input(empty, empty), &SearchSettings::default(), &c).unwrap();
    assert_eq!(r.completion, Completion::Cancelled);
    assert!(matches!(
        r.input_check,
        InputCheck::Partial { checked: 0, .. }
    ));
    metrics::assert_well_formed(&r);
    for q in [
        DQuat::from_array([0.; 4]),
        DQuat::from_xyzw(f64::MAX, 0., 0., f64::MAX),
        DQuat::from_xyzw(1e-300, 0., 0., 1e-300),
    ] {
        let seeds = [Rigid {
            rotation: q,
            translation: DVec3::ZERO,
        }];
        let mut i = input(empty, empty);
        i.seeds = &seeds;
        metrics::assert_well_formed(&search(&i));
    }
}

/// Every numeric field is checked before any surface query; a partial pass is
/// explicit.
#[test]
#[expect(
    clippy::cast_possible_truncation,
    reason = "exhaustive scalar-field mutation table includes NaN and infinity conversion"
)]
fn nonfinite_input_is_the_only_numeric_error() {
    let empty = Soup {
        positions: &[],
        indices: &[],
        mask: None,
    };
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for side in 0..2 {
            for scalar in 0..4 {
                let mut positions = [0f32; 4];
                positions[scalar] = bad as f32;
                let soup = Soup {
                    positions: &positions,
                    indices: &[],
                    mask: Some(&[1]),
                };
                let i = if side == 0 {
                    input(soup, empty)
                } else {
                    input(empty, soup)
                };
                assert_eq!(
                    search_alignment(&i, &SearchSettings::default(), &SearchControl::default()),
                    Err(AlignmentInputError::NonFinite {
                        field: if side == 0 {
                            InputField::MovingPositions
                        } else {
                            InputField::FixedPositions
                        },
                        index: scalar
                    })
                );
            }
        }
        assert_nonfinite_affines_are_rejected(empty, bad);
        assert_nonfinite_seeds_are_rejected(empty, bad);
        assert_nonfinite_landmarks_are_rejected(empty, bad);
    }
    assert_cancelled_and_degenerate_searches_are_well_formed(empty);
}
