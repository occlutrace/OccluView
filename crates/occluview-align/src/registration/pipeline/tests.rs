use super::spacings;
use crate::{
    AlignmentInput, CancelFlag, Completion, MeshInput, Rigid, SearchControl, SearchSettings, Soup,
    search_alignment,
};
use glam::DAffine3;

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
