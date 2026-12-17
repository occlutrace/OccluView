use super::*;

#[test]
fn a_cap_reusing_a_surface_triangle_is_detected_whatever_its_winding() {
    let taken = TakenTriangles::from([[0, 1, 2]]);
    assert!(cap_duplicates_surface(&[[2, 0, 1]], &taken));
    assert!(!cap_duplicates_surface(&[[0, 1, 3]], &taken));
    assert!(!cap_duplicates_surface(
        &[[2, 0, 1]],
        &TakenTriangles::new()
    ));
}

#[test]
fn cap_piercing_is_scale_independent() {
    for scale in [1.0e-20_f32, 1.0e-4, 1.0, 1.0e20] {
        let cap = [GuardTriangle {
            ids: [0, 1, 2],
            positions: [Vec3::ZERO, Vec3::X, Vec3::Y].map(|point| point * scale),
        }];
        let surround = [GuardTriangle {
            ids: [3, 4, 5],
            positions: [
                Vec3::new(0.25, 0.25, -1.0),
                Vec3::new(0.25, 0.25, 1.0),
                Vec3::new(0.25, 1.0, 1.0),
            ]
            .map(|point| point * scale),
        }];
        assert!(
            cap_pierces(&cap, &surround),
            "cap piercing must be detected at scale {scale}"
        );
        assert!(
            cap_pierces(&surround, &cap),
            "piercing is symmetric at scale {scale}"
        );
    }
}
