use super::*;

#[test]
fn cone_frame_matches_the_donor_basis_for_irregular_normals() {
    for inward in [
        DVec3::new(0.31, -0.71, 0.63).normalize(),
        DVec3::new(0.94, 0.2, -0.27).normalize(),
    ] {
        let helper = if inward.x.abs() < 0.9 {
            DVec3::X
        } else {
            DVec3::Y
        };
        let expected_u = inward.cross(helper).normalize();
        let expected_w = inward.cross(expected_u).normalize();
        let (u, w) = WallProbe::cone_frame(inward);
        assert_eq!(u, expected_u);
        assert_eq!(w, expected_w);
        assert!(u.dot(w).abs() < 1e-12);
        assert!(inward.dot(u).abs() < 1e-12);
        assert!(inward.dot(w).abs() < 1e-12);
    }
}

#[test]
fn broad_wall_faces_stay_out_of_the_grid_and_still_measure() {
    let verts = vec![
        -10.0, -10.0, 0.0, 10.0, -10.0, 0.0, 0.0, 10.0, 0.0, -10.0, -10.0, -1.0, 0.0, 10.0, -1.0,
        10.0, -10.0, -1.0,
    ];
    let probe = WallProbe::new(verts, vec![0, 1, 2, 3, 4, 5], 10.0, 8, 30.0);
    assert!(probe.cell_triangles.len() <= 4_096);
    let wall = probe.thickness_at_pose(DVec3::ZERO, DVec3::Z);
    assert!(
        (wall - 1.0).abs() < 0.05,
        "spilled faces must still bound a wall, got {wall}"
    );
}
