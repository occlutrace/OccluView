use crate::sculpt_session::kernel::remesh::LocalSurface;
use crate::sculpt_session::kernel::*;

#[test]
fn local_surface_accepts_a_flat_retriangulation_but_not_a_cut_across_a_ridge() {
    let (a, b) = (DVec3::new(0.0, 0.0, 0.0), DVec3::new(1.0, 1.0, 0.0));
    let (c, d) = (DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 1.0, 0.0));
    let tolerance = 0.01;
    let mut flat = LocalSurface::new();
    assert!(flat.push(0, [a, c, b]));
    assert!(flat.push(1, [a, b, d]));
    assert!(flat.covers([c, d, a], tolerance, Some(0)));
    assert!(flat.covers([c, b, d], tolerance, Some(1)));
    let (ridge_a, ridge_b) = (
        (a + DVec3::new(0.0, 0.0, 0.1)),
        (b + DVec3::new(0.0, 0.0, 0.1)),
    );
    let mut ridge = LocalSurface::new();
    assert!(ridge.push(0, [ridge_a, c, ridge_b]));
    assert!(ridge.push(1, [ridge_a, ridge_b, d]));
    assert!(!ridge.covers([c, d, ridge_a], tolerance, Some(0)));
    let (landing, distance) = ridge.nearest(DVec3::new(0.5, 0.5, 0.3)).unwrap();
    assert!((distance - 0.2).abs() < 1e-12);
    assert!((landing.z - 0.1).abs() < 1e-12);
}

#[test]
fn local_surface_refuses_a_face_after_its_capacity_is_full() {
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
    let mut patch = LocalSurface::new();
    assert!(
        patch.nearest(DVec3::ZERO).is_none(),
        "an empty patch has no landing point"
    );
    for face in 0..32 {
        assert!(patch.push(face, corners));
    }
    assert!(
        !patch.push(32, corners),
        "a full patch refuses another face"
    );
}

#[test]
fn local_surface_within_falls_back_when_the_hint_face_misses() {
    use crate::sculpt_session::kernel::remesh::LocalSurface;
    let mut patch = LocalSurface::new();
    assert!(patch.push(0, [DVec3::ZERO, DVec3::X, DVec3::Y]));
    assert!(patch.push(
        1,
        [
            DVec3::new(2.0, 0.0, 0.0),
            DVec3::new(3.0, 0.0, 0.0),
            DVec3::new(2.0, 1.0, 0.0),
        ]
    ));
    assert!(patch.within(DVec3::new(2.5, 0.25, 0.0), 0.01, Some(0)));
    assert!(patch.within(DVec3::new(2.5, 0.25, 0.0), 0.01, Some(9)));
    assert!(!patch.within(DVec3::new(2.5, 0.25, 1.0), 0.01, Some(1)));
}
