//! Property tests for rigid algebra and local registration.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "property fixtures keep coordinates in bounded ranges before f32 conversion"
)]

use std::time::Duration;

use glam::{DAffine3, DQuat, DVec3};
use occluview_align::{
    AlignmentInput, CancelFlag, MeshInput, Rigid, SearchControl, SearchProfile, SearchSettings,
    Soup, search_alignment,
};
use proptest::prelude::*;

fn surface() -> (Vec<f32>, Vec<u32>) {
    const U: usize = 32;
    const V: usize = 16;
    let mut positions = Vec::with_capacity(U * V * 3);
    for row in 0..V {
        let y = (row as f64 - V as f64 * 0.5) * 0.7;
        for column in 0..U {
            let x = (column as f64 - U as f64 * 0.5) * 0.7;
            let z = 1.2 * (x * 0.45).sin() + 0.5 * (y * 0.6).cos() + 0.03 * x * y;
            positions.extend_from_slice(&[x as f32, y as f32, z as f32]);
        }
    }
    let mut indices = Vec::with_capacity((U - 1) * (V - 1) * 6);
    let index = |column: usize, row: usize| (row * U + column) as u32;
    for row in 0..V - 1 {
        for column in 0..U - 1 {
            indices.extend_from_slice(&[
                index(column, row),
                index(column + 1, row),
                index(column + 1, row + 1),
                index(column, row),
                index(column + 1, row + 1),
                index(column, row + 1),
            ]);
        }
    }
    (positions, indices)
}

fn transform(positions: &[f32], pose: Rigid) -> Vec<f32> {
    positions
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|point| {
            let moved = pose.apply(DVec3::new(
                f64::from(point[0]),
                f64::from(point[1]),
                f64::from(point[2]),
            ));
            [moved.x as f32, moved.y as f32, moved.z as f32]
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn rigid_inverse_round_trips_points(
        axis in prop::array::uniform3(-1.0f64..1.0),
        angle in -std::f64::consts::PI..std::f64::consts::PI,
        translation in prop::array::uniform3(-50.0f64..50.0),
        point in prop::array::uniform3(-100.0f64..100.0),
    ) {
        let axis = DVec3::from_array(axis);
        prop_assume!(axis.length() > 1e-6);
        let point = DVec3::from_array(point);
        let pose = Rigid::new(
            DQuat::from_axis_angle(axis.normalize(), angle),
            DVec3::from_array(translation),
        );
        let back = pose.inverse().apply(pose.apply(point));
        prop_assert!((back - point).length() <= 1e-9 * (1.0 + point.length()));
        let composed = pose.compose(&pose.inverse());
        prop_assert!(composed.is_finite());
        prop_assert!((composed.apply(point) - point).length() <= 1e-8 * (1.0 + point.length()));
    }

    #[test]
    fn local_search_restores_a_small_rigid_motion(
        axis in prop::array::uniform3(-1.0f64..1.0),
        angle in -0.04f64..0.04,
        translation in prop::array::uniform3(-0.4f64..0.4),
    ) {
        let axis = DVec3::from_array(axis);
        prop_assume!(axis.length() > 1e-6);
        let truth = Rigid::new(
            DQuat::from_axis_angle(axis.normalize(), angle),
            DVec3::from_array(translation),
        );
        let (moving, indices) = surface();
        let fixed = transform(&moving, truth);
        let seeds = [Rigid::IDENTITY];
        let input = AlignmentInput {
            moving: MeshInput {
                soup: Soup {
                    positions: &moving,
                    indices: &indices,
                    mask: None,
                },
                world_from_local: DAffine3::IDENTITY,
                revision: 0,
            },
            fixed: MeshInput {
                soup: Soup {
                    positions: &fixed,
                    indices: &indices,
                    mask: None,
                },
                world_from_local: DAffine3::IDENTITY,
                revision: 0,
            },
            landmarks: &[],
            seeds: &seeds,
        };
        let settings = SearchSettings::for_profile(SearchProfile::Local);
        let control = SearchControl::new(CancelFlag::new(), Duration::from_secs(5));
        let result = search_alignment(&input, &settings, &control);
        prop_assert!(result.is_ok(), "search failed: {:?}", result.err());
        let Ok(result) = result else {
            return Ok(());
        };
        prop_assert!(!result.candidates.is_empty());
        let found = result.candidates[0].pose;
        let moving_point = DVec3::new(
            f64::from(moving[0]),
            f64::from(moving[1]),
            f64::from(moving[2]),
        );
        let error = (found.apply(moving_point) - truth.apply(moving_point)).length();
        prop_assert!(error < 0.8, "pose error {error} mm");
    }
}
