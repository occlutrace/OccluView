use super::*;

#[test]
fn empty_is_empty() {
    assert!(Aabb::EMPTY.is_empty());
}

#[test]
fn enclose_single_point() {
    let b = Aabb::EMPTY.enclose_point(Vec3::new(1.0, 2.0, 3.0));
    assert!(!b.is_empty());
    assert_eq!(b.min, Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(b.max, Vec3::new(1.0, 2.0, 3.0));
}

#[test]
fn enclose_two_points_grows_bounds() {
    let b = Aabb::enclose_points([Vec3::new(-1.0, 0.0, 0.0), Vec3::new(2.0, 4.0, -3.0)]);
    assert_eq!(b.min, Vec3::new(-1.0, 0.0, -3.0));
    assert_eq!(b.max, Vec3::new(2.0, 4.0, 0.0));
    assert_eq!(b.center(), Vec3::new(0.5, 2.0, -1.5));
}

#[test]
fn enclose_box_unions_two_boxes() {
    let a = Aabb::from_min_max(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 2.0, 3.0));
    let b = Aabb::from_min_max(Vec3::new(-1.0, 1.0, 2.0), Vec3::new(4.0, 5.0, 6.0));
    let union = a.enclose_box(b);
    assert_eq!(union.min, Vec3::new(-1.0, 0.0, 0.0));
    assert_eq!(union.max, Vec3::new(4.0, 5.0, 6.0));
}

#[test]
fn enclose_box_treats_an_empty_box_as_identity() {
    let box_ = Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0));
    assert_eq!(Aabb::EMPTY.enclose_box(box_), box_);
    assert_eq!(box_.enclose_box(Aabb::EMPTY), box_);
}

#[test]
fn dimensions_report_in_mm() {
    let b = Aabb::from_min_max(Vec3::ZERO, Vec3::new(10.0, 20.0, 30.0));
    let [w, h, d] = b.dimensions_mm();
    assert_eq!(w.as_mm(), 10.0);
    assert_eq!(h.as_mm(), 20.0);
    assert_eq!(d.as_mm(), 30.0);
}

#[test]
fn half_diagonal_of_unit_cube() {
    let b = Aabb::from_min_max(Vec3::ZERO, Vec3::ONE);
    let expected = 0.5_f32 * 3.0_f32.sqrt();
    assert!(
        (b.half_diagonal() - expected).abs() < 1e-5,
        "got {} expected {expected}",
        b.half_diagonal()
    );
}

#[test]
fn half_diagonal_stays_finite_for_large_finite_coordinates() {
    let b = Aabb::from_min_max(Vec3::ZERO, Vec3::splat(1.0e38));
    let diagonal = b.half_diagonal();
    assert!(diagonal.is_finite(), "got {diagonal}");
    let expected = (0.5_f64 * 3.0_f64.sqrt() * 1.0e38) as f32;
    assert!(
        (diagonal - expected).abs() <= expected * 1e-6,
        "got {diagonal}, expected about {expected}"
    );
}

#[test]
fn center_stays_finite_for_large_finite_coordinates() {
    let b = Aabb::from_min_max(Vec3::splat(2e38), Vec3::splat(3e38));
    let center = b.center();
    assert!(center.is_finite(), "got {center:?}");
    assert!((center.x - 2.5e38).abs() < 1e31, "got {center:?}");

    let symmetric = Aabb::from_min_max(Vec3::splat(-3e38), Vec3::splat(3e38));
    assert_eq!(symmetric.center(), Vec3::ZERO);
}

#[test]
fn a_ray_from_outside_enters_at_the_near_face() {
    let box_ = Aabb {
        min: Vec3::new(-1.0, -1.0, -1.0),
        max: Vec3::new(1.0, 1.0, 1.0),
    };
    let hit = box_.ray_entry(Vec3::new(0.0, 0.0, 5.0), -Vec3::Z);
    assert!(hit.is_some(), "a ray aimed at the box should enter it");
    let Some(hit) = hit else { return };
    assert!((hit.z - 1.0).abs() < 1e-5, "entered at {hit:?}");
}

#[test]
fn a_ray_starting_inside_resolves_to_its_own_origin() {
    let box_ = Aabb {
        min: Vec3::splat(-1.0),
        max: Vec3::splat(1.0),
    };
    let hit = box_.ray_entry(Vec3::ZERO, Vec3::X);
    assert_eq!(hit, Some(Vec3::ZERO));
}

#[test]
fn a_ray_that_misses_answers_nothing() {
    let box_ = Aabb {
        min: Vec3::splat(-1.0),
        max: Vec3::splat(1.0),
    };
    assert!(box_.ray_entry(Vec3::new(5.0, 5.0, 5.0), Vec3::X).is_none());
    assert!(box_.ray_entry(Vec3::new(0.0, 9.0, 0.0), Vec3::X).is_none());
}

#[test]
fn ray_entry_rejects_empty_boxes_and_non_finite_input() {
    let box_ = Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0));
    let nan_box = Aabb::from_min_max(Vec3::splat(f32::NAN), Vec3::splat(1.0));

    assert!(Aabb::EMPTY.ray_entry(Vec3::ZERO, Vec3::X).is_none());
    assert!(nan_box.ray_entry(Vec3::ZERO, Vec3::X).is_none());
    assert!(
        box_.ray_entry(Vec3::new(f32::NAN, 0.0, 0.0), Vec3::X)
            .is_none()
    );
    assert!(
        box_.ray_entry(Vec3::ZERO, Vec3::new(0.0, f32::INFINITY, 0.0))
            .is_none()
    );
}

#[test]
fn empty_box_has_no_ray_entry() {
    let from_origin = Aabb::EMPTY.ray_entry(Vec3::ZERO, Vec3::new(0.3, 0.5, -0.8));
    assert!(from_origin.is_none());
    let from_elsewhere = Aabb::EMPTY.ray_entry(Vec3::new(4.0, -2.0, 7.0), Vec3::new(1.1, 2.2, 3.3));
    assert!(from_elsewhere.is_none());
}

#[test]
fn zero_direction_has_no_ray_entry() {
    let box_ = Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0));
    assert!(box_.ray_entry(Vec3::ZERO, Vec3::ZERO).is_none());
    assert!(
        box_.ray_entry(Vec3::new(0.0, 0.0, 2.0), Vec3::ZERO)
            .is_none()
    );
}

#[test]
fn ray_entry_tracks_a_near_parallel_component_without_leaving_the_box() {
    let box_ = Aabb::from_min_max(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 2.0e8, 1.0));
    let origin = Vec3::new(1.0, 2.3e8, 0.0);
    let direction = Vec3::new(-1.0e-7, -1.0, 0.0).normalize();
    assert!(box_.ray_entry(origin, direction).is_none());
}

#[test]
fn ray_entry_handles_large_finite_coordinates() {
    let box_ = Aabb::from_min_max(Vec3::new(2.0e38, -1.0, -1.0), Vec3::new(3.0e38, 1.0, 1.0));
    let hit = box_
        .ray_entry(Vec3::new(-1.5e38, 0.0, 0.0), Vec3::X)
        .expect("a finite ray crossing the box must enter it");
    assert!(hit.is_finite(), "hit {hit:?}");
    assert!((hit.x - 2.0e38).abs() <= 1.0e31, "hit {hit:?}");
}
