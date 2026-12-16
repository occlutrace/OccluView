//! Crop, noise, shell, symmetry and scale gates split from the registration suite.

use super::*;
use occluview_align::{Confidence, EvidenceReason, Metric, RegionPolicy};

#[test]
fn smooth_crop_keeps_uncertain_pose() {
    let spec = arch::ArchSpec {
        teeth: 0,
        palate_mm: 0.,
        ..arch::ArchSpec::default()
    };
    let fixed = arch::dental_arch(&spec);
    let crop = operators::crop_by_area(
        &operators::resample_density(&fixed, 1.),
        0.3,
        operators::CropWindow::Centered,
    );
    let (information, _) = metrics::reference_information(&crop);
    println!("ID10 independent weakest eigenvalue={}", information[0]);
    assert!(information[0] < 1e-4);
    let accuracy = Accuracy {
        id: "ID10",
        truth: Rigid::IDENTITY,
        tolerance: [180., 100.],
        top1: false,
    };
    let observation = observe(&crop, &fixed, &accuracy, &unsigned());
    assert!(
        observation
            .result
            .candidates
            .iter()
            .all(|c| matches!(c.confidence, Confidence::Weak | Confidence::Ambiguous))
    );
    assert!(
        observation.result.completion == Completion::Complete && observation.probe_rms_mm <= 0.5
    );
}

#[test]
fn density_ratio_does_not_reweight() {
    let pair = operators::density_pair(&arch::ArchSpec::default());
    let mut passed = 0;
    let mut overlap = Vec::new();
    for roles in [(&pair[0], &pair[1]), (&pair[1], &pair[0])] {
        let accuracy = Accuracy {
            id: "ID11",
            truth: small_truth(),
            tolerance: [0.3, 0.07],
            top1: true,
        };
        let moving = operators::rigid_offset(roles.0, accuracy.truth);
        let observation = observe(&moving, roles.1, &accuracy, &unsigned());
        if let Metric::Measured(value) = observation.result.candidates[0].evidence.overlap_smaller {
            overlap.push(value);
        }
        passed += usize::from(observation.passes(&accuracy));
    }
    assert_eq!(overlap.len(), 2);
    assert_eq!(passed, 2);
    assert!((overlap[0] - overlap[1]).abs() <= 0.03);
}

/// Search the fixed noise seeds; all but at most one run must meet the limits.
fn noisy_corpus(sigma: f64, id: &str, tolerance: [f64; 2], top1: bool, rms: f64) {
    let fixed = arch::dental_arch(&arch::ArchSpec::default());
    let remesh = operators::resample_density(&fixed, 1.);
    let mut passed = 0;
    for seed in 0..20 {
        println!("{id} seed={seed}");
        let noise = support::NoiseSpec {
            sigma_mm: sigma,
            seed: 20_261_002 + seed,
            correlation_mm: None,
        };
        let moving =
            operators::rigid_offset(&operators::normal_noise(&remesh, noise), small_truth());
        let accuracy = Accuracy {
            id,
            truth: small_truth(),
            tolerance,
            top1,
        };
        let observation = observe(&moving, &fixed, &accuracy, &unsigned());
        passed += usize::from(observation.passes(&accuracy) && observation.probe_rms_mm <= rms);
    }
    println!("{id}: complete recall={passed}/20");
    assert!(passed >= 19, "{id}: {passed}/20");
}

#[test]
fn low_noise_is_supported() {
    noisy_corpus(0.02, "ID12", [0.25, 0.05], true, 0.06);
}

#[test]
fn higher_noise_still_recovers() {
    noisy_corpus(0.06, "ID13", [0.5, 0.1], false, 0.12);
}

#[test]
fn outlier_area_is_trimmed() {
    let fixed = arch::dental_arch(&arch::ArchSpec::default());
    let moving = operators::rigid_offset(
        &operators::outliers(&operators::resample_density(&fixed, 1.), 0.3, 17),
        small_truth(),
    );
    let accuracy = Accuracy {
        id: "ID14",
        truth: small_truth(),
        tolerance: [0.5, 0.1],
        top1: false,
    };
    assert!(observe(&moving, &fixed, &accuracy, &unsigned()).passes(&accuracy));
}

fn shell_case(id: &str, roles_swapped: bool, extent: bool) {
    let spec = arch::ArchSpec {
        teeth: 0,
        ..arch::ArchSpec::default()
    };
    let gum = arch::dental_arch(&spec);
    let reference = operators::resample_density(&gum, 1.);
    let mut shell = arch::prosthesis_shell(&gum, 2., &arch::ArchSpec::default());
    if extent {
        shell = operators::outer_extent(&shell, gum.area());
    }
    let truth = Rigid::new(
        DQuat::from_axis_angle(DVec3::new(1., 2., 3.).normalize(), 57.3f64.to_radians()),
        DVec3::new(7., -5., 4.),
    );
    let moving = operators::rigid_offset(&reference, truth);
    let mut passed = 0;
    for normal_policy in [NormalPolicy::Opposed, NormalPolicy::Unsigned] {
        let settings = SearchSettings {
            normal_policy,
            ..SearchSettings::default()
        };
        let accuracy = Accuracy {
            id,
            truth: if roles_swapped {
                truth.inverse()
            } else {
                truth
            },
            tolerance: if extent { [0.75, 0.15] } else { [0.5, 0.1] },
            top1: false,
        };
        let observation = if roles_swapped {
            observe(&shell, &moving, &accuracy, &settings)
        } else {
            observe(&moving, &shell, &accuracy, &settings)
        };
        passed += usize::from(observation.passes(&accuracy));
    }
    assert_eq!(passed, 2);
}

#[test]
fn gum_intaglio_with_outer_teeth() {
    shell_case("ID16", false, false);
}

#[test]
fn shell_and_gum_roles_swap() {
    shell_case("ID17", true, false);
}

#[test]
fn outer_extent_tenfold() {
    shell_case("ID18", false, true);
}

#[test]
fn intaglio_roi_disambiguates() {
    let spec = arch::ArchSpec {
        teeth: 0,
        ..arch::ArchSpec::default()
    };
    let gum = arch::dental_arch(&spec);
    let shell = arch::prosthesis_shell(&gum, 2., &arch::ArchSpec::default());
    let noise = support::NoiseSpec {
        sigma_mm: 0.02,
        seed: 19,
        correlation_mm: None,
    };
    let moving = operators::rigid_offset(
        &operators::normal_noise(&operators::resample_density(&gum, 1.), noise),
        small_truth(),
    );
    let mask = operators::reference_roi(&shell, &[2]);
    let mut input = alignment_input(moving.soup(), shell.soup());
    input.fixed.soup.mask = Some(&mask);
    let settings = SearchSettings {
        reference_regions: RegionPolicy::ReferenceRoi,
        normal_policy: NormalPolicy::Opposed,
        ..SearchSettings::default()
    };
    let accuracy = Accuracy {
        id: "ID19",
        truth: small_truth(),
        tolerance: [0.3, 0.07],
        top1: true,
    };
    let observation = observe_input(&input, &moving, &accuracy, &settings);
    assert!(observation.passes(&accuracy) && observation.probe_rms_mm <= 0.08);
}

#[test]
fn same_plane_has_free_motion() {
    let plane = arch::plane();
    let settings = SearchSettings::default();
    let accuracy = Accuracy {
        id: "ID25",
        truth: Rigid::IDENTITY,
        tolerance: [180., 100.],
        top1: true,
    };
    let observation = observe(&plane, &plane, &accuracy, &settings);
    let evidence = &observation.result.candidates[0].evidence;
    assert!(matches!(evidence.info_eigenvalues, Metric::Measured(values) if values[0] <= 1e-8));
    assert!(evidence.weak_twists.len() >= 3);
    assert!(
        observation
            .result
            .candidates
            .iter()
            .all(|c| !matches!(c.confidence, Confidence::Verified | Confidence::Probable))
    );
    assert_eq!(observation.result.completion, Completion::Complete);
}

#[test]
fn same_cylinder_has_free_motion() {
    let cylinder = arch::cylinder();
    let accuracy = Accuracy {
        id: "ID26",
        truth: Rigid::IDENTITY,
        tolerance: [180., 100.],
        top1: false,
    };
    let observation = observe(&cylinder, &cylinder, &accuracy, &SearchSettings::default());
    assert!(observation.result.candidates.len() >= 2);
    assert!(
        observation
            .result
            .candidates
            .iter()
            .all(|c| c.confidence != Confidence::Verified)
    );
    assert_eq!(observation.result.completion, Completion::Complete);
}

#[test]
fn same_sphere_has_free_rotations() {
    let sphere = arch::sphere();
    let accuracy = Accuracy {
        id: "ID27",
        truth: Rigid::IDENTITY,
        tolerance: [180., 100.],
        top1: false,
    };
    let observation = observe(&sphere, &sphere, &accuracy, &SearchSettings::default());
    assert!(
        observation
            .result
            .candidates
            .iter()
            .all(|c| !matches!(c.confidence, Confidence::Verified | Confidence::Probable))
    );
    assert_eq!(observation.result.completion, Completion::Complete);
}

/// Search the asymmetry seeds at `factor` scale; every run must end Weak or Ambiguous.
fn scale_corpus(factor: f64, id: &str) {
    let mut unverified = 0;
    for seed in 0..20 {
        let spec = arch::ArchSpec {
            grid: [40, 10],
            asymmetry_seed: seed,
            ..arch::ArchSpec::default()
        };
        let fixed = arch::dental_arch(&spec);
        let moving = operators::scale_geometry(&operators::resample_density(&fixed, 1.), factor);
        let accuracy = Accuracy {
            id,
            truth: Rigid::IDENTITY,
            tolerance: [180., 1e6],
            top1: false,
        };
        let observation = observe(&moving, &fixed, &accuracy, &SearchSettings::default());
        for candidate in &observation.result.candidates {
            assert!(matches!(
                candidate.confidence,
                Confidence::Weak | Confidence::Ambiguous
            ));
        }
        unverified += usize::from(observation.result.completion == Completion::Complete);
    }
    println!("{id} bounded rigid cases={unverified}/20");
    assert_eq!(unverified, 20);
}

#[test]
fn physical_scale_is_not_fitted_away_factor110() {
    scale_corpus(1.1, "ID29-110");
}

#[test]
fn physical_scale_is_not_fitted_away_factor254() {
    scale_corpus(25.4, "ID29-254");
}

#[test]
fn reference_fit_preserves_change() {
    let fixed = arch::dental_arch(&arch::ArchSpec::default());
    let changed = operators::change_region(&fixed, 0.2, 1.);
    let changed_crop = operators::crop_by_area(&fixed, 0.2, operators::CropWindow::OneSided);
    let cutoff = changed_crop
        .parameters
        .iter()
        .map(|uv| uv[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let mask: Vec<_> = fixed
        .parameters
        .iter()
        .map(|uv| u8::from(uv[0] <= cutoff))
        .collect();
    let moving = operators::rigid_offset(&changed, small_truth());
    let mut input = alignment_input(moving.soup(), fixed.soup());
    input.moving.soup.mask = Some(&mask);
    input.fixed.soup.mask = Some(&mask);
    let settings = SearchSettings {
        reference_regions: RegionPolicy::ReferenceRoi,
        ..unsigned()
    };
    let accuracy = Accuracy {
        id: "ID30",
        truth: small_truth(),
        tolerance: [0.25, 0.05],
        top1: true,
    };
    let observation = observe_input(&input, &moving, &accuracy, &settings);
    let pose = observation.result.candidates[0].pose;
    let mut differences: Vec<_> = mask
        .iter()
        .enumerate()
        .filter(|(_, value)| **value != 0)
        .map(|(i, _)| pose.apply(moving.point(i)).distance(fixed.point(i)))
        .collect();
    differences.sort_by(f64::total_cmp);
    let median = differences[differences.len() / 2];
    println!("ID30 changed-region oracle median_mm={median}");
    assert!(observation.passes(&accuracy) && median >= 0.8);
}

#[test]
fn mixed_winding_is_explained() {
    let fixed = arch::dental_arch(&arch::ArchSpec::default());
    let moving = operators::invert_winding(
        &operators::rigid_offset(&operators::resample_density(&fixed, 1.), small_truth()),
        true,
    );
    let accuracy = Accuracy {
        id: "ID31",
        truth: small_truth(),
        tolerance: [0.5, 0.1],
        top1: false,
    };
    let observation = observe(&moving, &fixed, &accuracy, &unsigned());
    assert!(
        observation
            .result
            .candidates
            .iter()
            .any(|c| c.reasons.contains(&EvidenceReason::MissingNormals))
    );
    assert!(
        observation
            .result
            .candidates
            .iter()
            .all(|c| !c.reasons.contains(&EvidenceReason::PolicyConflict))
    );
    assert!(observation.passes(&accuracy));
}
