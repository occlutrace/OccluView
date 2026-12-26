use super::spacings;
use crate::{
    AlignmentInput, CancelFlag, Completion, MeshInput, Metric, Rigid, SearchControl, SearchProfile,
    SearchSettings, Soup, search_alignment,
};
use glam::{DAffine3, DQuat, DVec3};

#[test]
fn cloud_spacings_follow_the_areas() {
    assert_eq!(spacings([4_000.0, 5_000.0]), [0.3, 1.0]);
    let [fine, coarse] = spacings([400.0, 5_000.0]);
    assert!((fine - 0.3).abs() < 1e-12);
    assert!((0.5..0.95).contains(&coarse), "{coarse}");
    let [fine, coarse] = spacings([200_000.0, 200_000.0]);
    assert!(fine > 0.9 && coarse > fine, "{fine} {coarse}");
}

#[test]
fn a_tiny_surface_keeps_the_coarse_spacing_floor() {
    assert_eq!(spacings([10.0, 20.0]), [0.3, 0.5]);
}

#[test]
fn triangles_below_the_area_floor_report_no_usable_surface() {
    let positions = [0.0_f32, 0.0, 0.0, 1.0e-7, 0.0, 0.0, 0.0, 1.0e-7, 0.0];
    let indices = [0_u32, 1, 2];
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    let mesh = MeshInput {
        soup,
        world_from_local: DAffine3::IDENTITY,
        revision: 0,
    };
    let input = AlignmentInput {
        moving: mesh,
        fixed: mesh,
        landmarks: &[],
        seeds: &[Rigid::IDENTITY],
    };
    let result = search_alignment(
        &input,
        &SearchSettings::default(),
        &SearchControl::new(CancelFlag::new(), std::time::Duration::from_secs(10)),
    )
    .expect("finite input");
    assert_eq!(result.completion, Completion::NoUsableSurface);
    assert_eq!(result.candidates[0].pose, Rigid::IDENTITY);
}

/// A 5 mm square plate in z = 0, symmetric under a half turn about the z axis.
fn symmetric_plate() -> (Vec<f32>, Vec<u32>) {
    const SIDE: usize = 10;
    let mut positions = Vec::new();
    for row in 0..=SIDE {
        for column in 0..=SIDE {
            #[expect(
                clippy::cast_precision_loss,
                reason = "the plate grid uses small integer indices"
            )]
            let (x, y) = (column as f32 * 0.5 - 2.5, row as f32 * 0.5 - 2.5);
            positions.extend_from_slice(&[x, y, 0.0]);
        }
    }
    let mut indices = Vec::new();
    for row in 0..SIDE {
        for column in 0..SIDE {
            let a = u32::try_from(row * (SIDE + 1) + column).expect("small grid index");
            let b = a + 1;
            let c = a + u32::try_from(SIDE + 1).expect("small row stride");
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    (positions, indices)
}

#[test]
fn rival_gap_includes_a_shortlisted_start_dropped_by_the_pose_cap() {
    let (positions, indices) = symmetric_plate();
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    let mesh = MeshInput {
        soup,
        world_from_local: DAffine3::IDENTITY,
        revision: 0,
    };
    let seeds = [
        Rigid::IDENTITY,
        Rigid::new(DQuat::from_rotation_z(std::f64::consts::PI), DVec3::ZERO),
    ];
    let input = AlignmentInput {
        moving: mesh,
        fixed: mesh,
        landmarks: &[],
        seeds: &seeds,
    };
    let settings = SearchSettings {
        profile: SearchProfile::Local,
        top_k: 1,
        wall_limit: std::time::Duration::from_secs(5),
        ..SearchSettings::default()
    };
    let control = SearchControl::new(CancelFlag::new(), std::time::Duration::from_secs(5));
    let result = search_alignment(&input, &settings, &control).expect("a finite plate is valid");
    assert_eq!(result.candidates.len(), 1);
    let gap = match result.candidates[0].evidence.rival_gap {
        Metric::Measured(value) => value,
        other @ Metric::Missing(_) => panic!("the rival score is measurable, got {other:?}"),
    };
    assert!(
        gap <= 1e-9,
        "the symmetric half-turn start has the same score, so its rival gap must be zero, got {gap}"
    );
}
