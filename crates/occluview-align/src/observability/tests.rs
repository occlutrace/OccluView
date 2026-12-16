//! Sensitivity and hidden-displacement tests on surfaces with known free directions.

use glam::{DMat3, DQuat, DVec3};

use occluview_geometry::surface::{CancelFlag, Soup, SurfaceIndex};

use super::{MIN_SAMPLES, NEGLIGIBLE_SENSITIVITY, observability};
use crate::{DeviationSettings, Observability, Orientation, Rigid, deviation, deviation_stats};

fn settings() -> DeviationSettings {
    DeviationSettings {
        influence_radius_mm: 5.0,
        orientation: Orientation::Match,
    }
}

fn soup<'a>(positions: &'a [f32], indices: &'a [u32]) -> Soup<'a> {
    Soup {
        positions,
        indices,
        mask: None,
    }
}

fn measure(positions: &[f32], indices: &[u32], pose: Rigid) -> Observability {
    let mesh = soup(positions, indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    observability(mesh, &index, pose, &settings(), &CancelFlag::new()).unwrap()
}

#[test]
fn a_plane_is_blind_to_two_slides_and_one_turn_and_sees_the_other_three() {
    let (positions, indices) = plane(20.0, 40);
    let seen = measure(&positions, &indices, Rigid::IDENTITY);

    for value in &seen.sensitivity[0..3] {
        assert!(
            *value < 1e-6,
            "a plane must be blind in three modes: {value}"
        );
    }
    for value in &seen.sensitivity[3..6] {
        assert!(
            (*value - 1.0).abs() < 1e-6,
            "and see the other three in full: {value}"
        );
    }
    assert!(seen.has_blind_direction());
    assert_eq!(
        seen.hidden_displacement_mm(0.01),
        f64::INFINITY,
        "a free slide is unbounded"
    );
}

#[test]
fn a_cylinder_is_blind_to_the_axial_slide_and_the_axial_turn() {
    let (positions, indices) = cylinder(5.0, 24.0, 96, 40);
    let seen = measure(&positions, &indices, Rigid::IDENTITY);

    assert!(seen.sensitivity[0] < 1e-3, "{:?}", seen.sensitivity);
    assert!(seen.sensitivity[1] < 0.05, "{:?}", seen.sensitivity);
    assert!(
        seen.sensitivity[2] > seen.sensitivity[1] * 10.0 && seen.sensitivity[2] > 0.5,
        "the other four modes are visible: {:?}",
        seen.sensitivity
    );
    let sideways = seen.blind_translation.truncate().length();
    let tipping = seen.blind_rotation.truncate().length();
    assert!(
        sideways < 0.05 && tipping < 0.05,
        "the blind mode must be the axial screw, got translation {:?} rotation {:?}",
        seen.blind_translation,
        seen.blind_rotation
    );
}

#[test]
fn a_sphere_is_blind_to_every_turn_and_sees_every_slide() {
    let (positions, indices) = sphere(5.0, 96, 48, 0.0);
    let seen = measure(&positions, &indices, Rigid::IDENTITY);

    // A faceted sphere turns imperfectly; the gap to the slides carries the claim.
    for value in &seen.sensitivity[0..3] {
        assert!(
            *value < 0.05,
            "a sphere turns freely: {:?}",
            seen.sensitivity
        );
    }
    assert!(
        seen.sensitivity[3] > seen.sensitivity[2] * 10.0,
        "the turns must be an order of magnitude less visible than the slides: {:?}",
        seen.sensitivity
    );
    for value in &seen.sensitivity[3..6] {
        assert!(
            *value > 0.4,
            "but it cannot slide anywhere: {:?}",
            seen.sensitivity
        );
    }
}

#[test]
fn texture_on_the_sphere_closes_every_blind_direction() {
    let (positions, indices) = sphere(5.0, 120, 60, 0.6);
    let seen = measure(&positions, &indices, Rigid::IDENTITY);

    assert!(
        seen.worst_sensitivity() > 0.1,
        "bumps give a rotation something to bite on: {:?}",
        seen.sensitivity
    );
    assert!(!seen.has_blind_direction());
    assert!(seen.best_sensitivity() <= 1.0 + 1e-9);
}

#[test]
fn the_sensitivities_are_ordered_and_bounded() {
    for (positions, indices) in [
        plane(20.0, 24),
        cylinder(5.0, 24.0, 64, 24),
        sphere(5.0, 64, 32, 0.4),
    ] {
        let seen = measure(&positions, &indices, Rigid::IDENTITY);
        for pair in seen.sensitivity.windows(2) {
            assert!(pair[0] <= pair[1] + 1e-12, "{:?}", seen.sensitivity);
        }
        assert!(seen.sensitivity[0] >= 0.0);
        assert!(seen.sensitivity[5] <= 1.0 + 1e-12);
    }
}

#[test]
fn the_pivot_is_the_centroid_of_the_measured_points() {
    let (positions, indices) = plane(20.0, 12);
    let offset = DVec3::Z;
    let seen = measure(&positions, &indices, Rigid::new(DQuat::IDENTITY, offset));
    assert_eq!(seen.samples, u32::try_from(positions.len() / 3).unwrap());
    assert!((seen.pivot - offset).length() < 1e-4);
}

#[test]
fn the_hidden_displacement_bound_recovers_a_known_offset_along_the_blind_mode() {
    const APPLIED_MM: f64 = 0.10;
    /// First-order band: a tenth below to a quarter above the applied offset.
    const BOUND_LOW: f64 = 0.9;
    const BOUND_HIGH: f64 = 1.25;

    let (positions, indices) = sphere(5.0, 120, 60, 0.6);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let seen = observability(
        mesh,
        &index,
        Rigid::IDENTITY,
        &settings(),
        &CancelFlag::new(),
    )
    .unwrap();

    let pose = twist(
        seen.pivot,
        seen.blind_rotation * APPLIED_MM,
        seen.blind_translation * APPLIED_MM,
    );
    let truth = rms_displacement(&positions, pose);
    assert!(
        (truth - APPLIED_MM).abs() < APPLIED_MM * 0.1,
        "the fixture should move by {APPLIED_MM} mm RMS, it moved by {truth}"
    );

    let map = deviation(mesh, &index, pose, &settings(), &CancelFlag::new());
    let reported = deviation_stats(&map, 0.2)
        .summary
        .expect("sphere(5.0, 120, 60, 0.6) clears MIN_MEASURED")
        .rms;
    assert!(
        reported < truth * 0.9,
        "this fixture is supposed to under-report: reported {reported} against {truth}"
    );

    let bound = seen.hidden_displacement_mm(reported);
    assert!(
        bound >= truth * BOUND_LOW,
        "the estimate understated a real displacement: {bound} against {truth}"
    );
    assert!(
        bound <= truth * BOUND_HIGH,
        "the estimate is looser than stated: {bound} against {truth}"
    );
}

#[test]
fn a_free_slide_reports_an_unbounded_hidden_displacement() {
    let (positions, indices) = cylinder(5.0, 24.0, 96, 40);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let seen = observability(
        mesh,
        &index,
        Rigid::IDENTITY,
        &settings(),
        &CancelFlag::new(),
    )
    .unwrap();

    let pose = Rigid::new(DQuat::IDENTITY, DVec3::Z * 0.30);
    let map = deviation(mesh, &index, pose, &settings(), &CancelFlag::new());
    let reported = deviation_stats(&map, 0.2)
        .summary
        .expect("cylinder(5.0, 24.0, 96, 40) clears MIN_MEASURED")
        .rms;

    assert!(
        reported < 0.06,
        "a 0.30 mm axial slide is nearly invisible here: {reported}"
    );
    assert!(
        seen.hidden_displacement_mm(reported) > 0.30,
        "and the bound must not claim otherwise"
    );
}

#[test]
fn a_non_finite_reported_rms_has_an_unbounded_hidden_displacement() {
    let (positions, indices) = sphere(5.0, 120, 60, 0.6);
    let seen = measure(&positions, &indices, Rigid::IDENTITY);
    assert!(seen.worst_sensitivity() > 0.1);
    assert_eq!(seen.hidden_displacement_mm(f64::NAN), f64::INFINITY);
    assert_eq!(seen.hidden_displacement_mm(f64::INFINITY), f64::INFINITY);
}

#[test]
fn a_negative_reported_rms_has_an_unbounded_hidden_displacement() {
    let (positions, indices) = sphere(5.0, 120, 60, 0.6);
    let seen = measure(&positions, &indices, Rigid::IDENTITY);
    assert!(seen.worst_sensitivity() > 0.1);
    let bound = seen.hidden_displacement_mm(1.0);
    assert_eq!(seen.hidden_displacement_mm(-bound), f64::INFINITY);
}

#[test]
fn nothing_in_reach_reports_no_sensitivity_rather_than_a_made_up_one() {
    let (positions, indices) = sphere(5.0, 48, 24, 0.4);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let far = Rigid::new(DQuat::IDENTITY, DVec3::Z * 500.0);
    assert!(
        observability(mesh, &index, far, &settings(), &CancelFlag::new()).is_none(),
        "an unmeasurable pair has no sensitivity to report"
    );
}

#[test]
fn settings_influence_radius_bounds_the_measured_samples() {
    let (positions, indices) = plane(20.0, 12);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let near = Rigid::new(DQuat::IDENTITY, DVec3::Z * 4.0);
    assert!(observability(mesh, &index, near, &settings(), &CancelFlag::new()).is_some());
    let far = Rigid::new(DQuat::IDENTITY, DVec3::Z * 6.0);
    assert!(observability(mesh, &index, far, &settings(), &CancelFlag::new()).is_none());
}

#[test]
fn vertices_beyond_the_fixed_border_carry_no_sensitivity() {
    let (positions, indices) = plane(20.0, 12);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let pose = Rigid::new(DQuat::IDENTITY, DVec3::X * 21.0);
    let settings = DeviationSettings {
        influence_radius_mm: 50.0,
        ..settings()
    };
    let cancel = CancelFlag::new();
    let map = deviation(mesh, &index, pose, &settings, &cancel);
    assert!(
        map.validity
            .iter()
            .all(|state| *state == crate::Validity::BeyondBorder)
    );
    assert!(
        observability(mesh, &index, pose, &settings, &cancel).is_none(),
        "unmeasured overhang cannot contribute sensitivity to the map"
    );
}

#[test]
fn sensitivity_samples_count_only_the_measured_overlap() {
    let (positions, indices) = plane(20.0, 12);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let pose = Rigid::new(DQuat::IDENTITY, DVec3::X * 10.0);
    let cancel = CancelFlag::new();
    let map = deviation(mesh, &index, pose, &settings(), &cancel);
    let measured = deviation_stats(&map, 0.01).measured;
    assert!(measured >= crate::MIN_MEASURED);
    assert!(usize::try_from(measured).unwrap() < mesh.vertex_count());
    let seen = observability(mesh, &index, pose, &settings(), &cancel).unwrap();
    assert_eq!(seen.samples, measured);
}

#[test]
fn an_all_excluded_mesh_has_no_observability() {
    let (positions, indices) = plane(20.0, 12);
    let mask = vec![crate::EXCLUDED; positions.len() / 3];
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let masked = Soup {
        positions: &positions,
        indices: &indices,
        mask: Some(&mask),
    };
    assert!(
        observability(
            soup(&positions, &indices),
            &index,
            Rigid::IDENTITY,
            &settings(),
            &CancelFlag::new()
        )
        .is_some(),
        "the same plane without a mask is observable"
    );
    assert!(
        observability(
            masked,
            &index,
            Rigid::IDENTITY,
            &settings(),
            &CancelFlag::new()
        )
        .is_none(),
        "excluded vertices must not contribute samples"
    );
}

#[test]
fn sensitivity_boundaries_are_inclusive_as_documented() {
    let seen = |worst: f64| Observability {
        sensitivity: [worst; 6],
        blind_rotation: DVec3::ZERO,
        blind_translation: DVec3::ZERO,
        pivot: DVec3::ZERO,
        samples: 32,
    };
    assert_eq!(
        seen(NEGLIGIBLE_SENSITIVITY).hidden_displacement_mm(1.0),
        f64::INFINITY
    );
    assert!(
        seen(2.0 * NEGLIGIBLE_SENSITIVITY)
            .hidden_displacement_mm(1.0)
            .is_finite()
    );
    assert_eq!(seen(f64::NAN).hidden_displacement_mm(1.0), f64::INFINITY);
    assert!(!seen(0.1).has_blind_direction());
    assert!(seen(0.099).has_blind_direction());
}

#[test]
fn observability_requires_at_least_the_minimum_sample_count() {
    let (positions, indices) = plane(20.0, 12);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let observed = |kept: usize| {
        let mut mask = vec![crate::EXCLUDED; positions.len() / 3];
        mask[..kept].fill(crate::INCLUDED);
        let moving = Soup {
            positions: &positions,
            indices: &indices,
            mask: Some(&mask),
        };
        observability(
            moving,
            &index,
            Rigid::IDENTITY,
            &settings(),
            &CancelFlag::new(),
        )
    };
    assert!(
        observed(MIN_SAMPLES - 1).is_none(),
        "one sample below the minimum must report nothing"
    );
    let seen = observed(MIN_SAMPLES).unwrap();
    assert_eq!(seen.samples, u32::try_from(MIN_SAMPLES).unwrap());
}

#[test]
fn a_cancelled_run_reports_nothing() {
    let (positions, indices) = sphere(5.0, 48, 24, 0.4);
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert!(observability(mesh, &index, Rigid::IDENTITY, &settings(), &cancel).is_none());
}

#[test]
fn a_surface_too_small_to_span_six_freedoms_reports_nothing() {
    let positions = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let indices = vec![0u32, 1, 2];
    let mesh = soup(&positions, &indices);
    let index = SurfaceIndex::build(mesh).unwrap();
    assert!(
        observability(
            mesh,
            &index,
            Rigid::IDENTITY,
            &settings(),
            &CancelFlag::new()
        )
        .is_none()
    );

    // On a line the metric is singular: rotation about it moves no sample.
    let line: Vec<f32> = (0..32u16)
        .flat_map(|step| [0.1 + f32::from(step) / 50.0, 0.25, 0.0])
        .collect();
    let moving = soup(&line, &[]);
    let cancel = CancelFlag::new();
    let map = deviation(moving, &index, Rigid::IDENTITY, &settings(), &cancel);
    assert_eq!(deviation_stats(&map, 0.01).measured, crate::MIN_MEASURED);
    assert!(observability(moving, &index, Rigid::IDENTITY, &settings(), &cancel).is_none());
}

#[test]
fn the_sensitivity_is_identical_whatever_thread_count_computed_it() {
    let (positions, indices) = sphere(5.0, 96, 48, 0.5);
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| measure(&positions, &indices, Rigid::IDENTITY))
    };
    assert_eq!(
        run(1),
        run(4),
        "the sensitivity must not drift with threads"
    );
    assert_eq!(run(1), run(9));
}

/// Rigid motion turning by `rotation` about `pivot` and translating by
/// `translation`; to first order its displacement is `ω × (p − pivot) + v`.
fn twist(pivot: DVec3, rotation: DVec3, translation: DVec3) -> Rigid {
    let angle = rotation.length();
    let turn = if angle > 0.0 {
        DQuat::from_axis_angle(rotation / angle, angle)
    } else {
        DQuat::IDENTITY
    };
    Rigid::new(turn, pivot + translation - DMat3::from_quat(turn) * pivot)
}

fn rms_displacement(positions: &[f32], pose: Rigid) -> f64 {
    let mut squares = 0.0;
    let mut count = 0usize;
    for point in positions.as_chunks::<3>().0 {
        let local = DVec3::new(
            f64::from(point[0]),
            f64::from(point[1]),
            f64::from(point[2]),
        );
        squares += (pose.apply(local) - local).length_squared();
        count += 1;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "test grid indices and coordinates are small integers"
    )]
    let total = count.max(1) as f64;
    (squares / total).sqrt()
}

fn quad_indices(cols: usize, rows: usize, wrap: bool) -> Vec<u32> {
    let stride = u32::try_from(cols).unwrap();
    let last = if wrap { stride } else { stride - 1 };
    let mut indices = Vec::new();
    for row in 0..u32::try_from(rows - 1).unwrap() {
        for col in 0..last {
            let next = if wrap { (col + 1) % stride } else { col + 1 };
            let corner = row * stride + col;
            let neighbour = row * stride + next;
            indices.extend_from_slice(&[corner, neighbour, corner + stride]);
            indices.extend_from_slice(&[neighbour, neighbour + stride, corner + stride]);
        }
    }
    indices
}

fn plane(size: f32, steps: usize) -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::new();
    for row in 0..steps {
        for col in 0..steps {
            #[expect(
                clippy::cast_precision_loss,
                reason = "test grid indices and coordinates are small integers"
            )]
            let x = col as f32 / (steps - 1) as f32 * size - size * 0.5;
            #[expect(
                clippy::cast_precision_loss,
                reason = "test grid indices and coordinates are small integers"
            )]
            let y = row as f32 / (steps - 1) as f32 * size - size * 0.5;
            positions.extend_from_slice(&[x, y, 0.0]);
        }
    }
    (positions, quad_indices(steps, steps, false))
}

fn cylinder(radius: f32, length: f32, around: usize, along: usize) -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::new();
    for ring in 0..along {
        #[expect(
            clippy::cast_precision_loss,
            reason = "test grid indices and coordinates are small integers"
        )]
        let z = ring as f32 / (along - 1) as f32 * length - length * 0.5;
        for step in 0..around {
            #[expect(
                clippy::cast_precision_loss,
                reason = "test grid indices and coordinates are small integers"
            )]
            let angle = step as f32 / around as f32 * std::f32::consts::TAU;
            positions.extend_from_slice(&[radius * angle.cos(), radius * angle.sin(), z]);
        }
    }
    (positions, quad_indices(around, along, true))
}

/// A sphere, optionally roughened by a radial ripple so its rotations stop being free.
fn sphere(radius: f32, around: usize, down: usize, texture: f32) -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::new();
    for ring in 0..down {
        #[expect(
            clippy::cast_precision_loss,
            reason = "test grid indices and coordinates are small integers"
        )]
        let polar = ring as f32 / (down - 1) as f32 * std::f32::consts::PI;
        for step in 0..around {
            #[expect(
                clippy::cast_precision_loss,
                reason = "test grid indices and coordinates are small integers"
            )]
            let azimuth = step as f32 / around as f32 * std::f32::consts::TAU;
            let bumped = radius + texture * (3.0 * azimuth).sin() * (4.0 * polar).sin();
            positions.extend_from_slice(&[
                bumped * polar.sin() * azimuth.cos(),
                bumped * polar.sin() * azimuth.sin(),
                bumped * polar.cos(),
            ]);
        }
    }
    (positions, quad_indices(around, down, true))
}
