//! Synthetic multiscale registration gates; no patient fixtures.
//! Elapsed time is printed for diagnosis, never asserted.
#![expect(
    clippy::unwrap_used,
    reason = "A failed search or an empty candidate list fails the test."
)]
#![expect(
    clippy::print_stdout,
    reason = "Case diagnostics are read with --nocapture; elapsed time is never asserted."
)]

#[path = "../support/mod.rs"]
mod support;

mod scenarios;

use std::sync::Mutex;
use std::time::Instant;

use glam::{DQuat, DVec3};

use occluview_align::{
    AlignmentInput, AlignmentSearchResult, CancelFlag, Completion, NormalPolicy, Rigid,
    SearchControl, SearchSettings, search_alignment,
};

use support::{
    SyntheticMesh, TEST_SEARCH_SAFETY_ALLOWANCE, alignment_input, arch, metrics, operators,
};

struct Accuracy<'a> {
    id: &'a str,
    truth: Rigid,
    /// Inclusive pose tolerance, `[degrees, millimeters]`.
    tolerance: [f64; 2],
    top1: bool,
}

struct Observation {
    result: AlignmentSearchResult,
    /// Pose error, `[degrees, millimeters]`.
    error: [f64; 2],
    /// Probe RMS error in millimeters.
    probe_rms_mm: f64,
}

impl Observation {
    fn passes(&self, accuracy: &Accuracy<'_>) -> bool {
        self.result.completion == Completion::Complete
            && self.error[0] <= accuracy.tolerance[0]
            && self.error[1] <= accuracy.tolerance[1]
    }
}

fn observe(
    moving: &SyntheticMesh,
    fixed: &SyntheticMesh,
    accuracy: &Accuracy<'_>,
    settings: &SearchSettings,
) -> Observation {
    observe_input(
        &alignment_input(moving.soup(), fixed.soup()),
        moving,
        accuracy,
        settings,
    )
}

/// Search a prepared request and return the best candidate's errors.
/// Panics when the search fails or a candidate is not a finite unit rotation.
fn observe_input(
    input: &AlignmentInput<'_>,
    moving: &SyntheticMesh,
    accuracy: &Accuracy<'_>,
    settings: &SearchSettings,
) -> Observation {
    // One search at a time, so concurrent tests cannot multiply resident geometry.
    static ADMISSION: Mutex<()> = Mutex::new(());
    let settings = SearchSettings {
        wall_limit: TEST_SEARCH_SAFETY_ALLOWANCE,
        ..settings.clone()
    };
    let (result, elapsed) = {
        let _alone = ADMISSION
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let clock = Instant::now();
        let control = SearchControl::new(CancelFlag::new(), TEST_SEARCH_SAFETY_ALLOWANCE);
        let result = search_alignment(input, &settings, &control).unwrap();
        (result, clock.elapsed())
    };
    metrics::assert_well_formed(&result);
    let count = if accuracy.top1 {
        1
    } else {
        result.candidates.len()
    };
    let best = result.candidates[..count]
        .iter()
        .map(|c| (c, metrics::pose_error(c.pose, accuracy.truth)))
        .min_by(|a, b| (a.1[0] + a.1[1]).total_cmp(&(b.1[0] + b.1[1])))
        .unwrap();
    let probes: Vec<_> = (0..moving.positions.len() / 3)
        .step_by((moving.positions.len() / 3 / 1024).max(1))
        .take(1024)
        .map(|i| moving.point(i))
        .collect();
    let probe = metrics::probe_error(best.0.pose, accuracy.truth, &probes);
    let error = best.1;
    println!(
        "{}: completion={:?} class={:?} pose_deg_mm={error:?} probe_rms_mm={} overlap={:?} rounds={} elapsed={elapsed:?}",
        accuracy.id,
        result.completion,
        best.0.confidence,
        probe[0],
        best.0.evidence.overlap_smaller,
        result.work.iterations
    );
    Observation {
        result,
        error,
        probe_rms_mm: probe[0],
    }
}

fn unsigned() -> SearchSettings {
    SearchSettings {
        normal_policy: NormalPolicy::Unsigned,
        ..SearchSettings::default()
    }
}

fn small_truth() -> Rigid {
    Rigid::new(
        DQuat::from_axis_angle(DVec3::new(1., 2., 3.).normalize(), 5f64.to_radians()),
        DVec3::new(3., -2., 1.),
    )
}

fn far_truth(index: u32) -> Rigid {
    let axis = DVec3::new(
        (f64::from(index) * 1.17 + 0.3).sin(),
        (f64::from(index) * 0.71 + 0.8).cos(),
        0.31 + f64::from(index) / 31.,
    )
    .normalize();
    Rigid::new(
        DQuat::from_axis_angle(axis, std::f64::consts::TAU * (f64::from(index) + 0.5) / 20.),
        DVec3::new(
            32. * (f64::from(index) + 0.2).sin(),
            27. * (f64::from(index) + 0.3).cos(),
            19.,
        ),
    )
}

struct CropCase<'a> {
    id: &'a str,
    fraction: f64,
    tolerance: [f64; 2],
    probe_rms_mm: f64,
    top1: bool,
    window: operators::CropWindow,
}

const WIDE_CROP_PROBE_RMS_MM: f64 = 0.12;

const CROP_CASES: &[CropCase<'static>] = &[
    CropCase {
        id: "ID04",
        fraction: 0.3,
        tolerance: [0.5, 0.1],
        probe_rms_mm: WIDE_CROP_PROBE_RMS_MM,
        top1: false,
        window: operators::CropWindow::Centered,
    },
    CropCase {
        id: "ID05",
        fraction: 0.5,
        tolerance: [0.3, 0.07],
        probe_rms_mm: 0.08,
        top1: true,
        window: operators::CropWindow::Centered,
    },
    CropCase {
        id: "ID06",
        fraction: 0.7,
        tolerance: [0.25, 0.05],
        probe_rms_mm: 0.06,
        top1: true,
        window: operators::CropWindow::Centered,
    },
    CropCase {
        id: "ID08",
        fraction: 0.3,
        tolerance: [0.5, 0.1],
        probe_rms_mm: WIDE_CROP_PROBE_RMS_MM,
        top1: false,
        window: operators::CropWindow::OneSided,
    },
    CropCase {
        id: "ID09",
        fraction: 0.3,
        tolerance: [0.5, 0.1],
        probe_rms_mm: 0.10,
        top1: false,
        window: operators::CropWindow::TwoIslands,
    },
];

fn crop_case(id: &str) {
    let case = CROP_CASES
        .iter()
        .find(|entry| entry.id == id)
        .unwrap_or_else(|| unreachable!("unknown crop case id"));
    let fixed = arch::dental_arch(&arch::ArchSpec::default());
    let crop = operators::crop_by_area(
        &operators::resample_density(&fixed, 1.),
        case.fraction,
        case.window,
    );
    let (values, cells) = metrics::reference_information(&crop);
    assert!(values[0] >= 0.004 && cells >= 200 && crop.area() >= 100.);
    let mut passed = 0;
    for truth in [Rigid::IDENTITY, far_truth(7)] {
        let accuracy = Accuracy {
            id: case.id,
            truth,
            tolerance: case.tolerance,
            top1: case.top1,
        };
        let moving = operators::rigid_offset(&crop, truth);
        let observation = observe(&moving, &fixed, &accuracy, &unsigned());
        passed += usize::from(
            observation.passes(&accuracy) && observation.probe_rms_mm <= case.probe_rms_mm,
        );
    }
    assert_eq!(passed, 2, "{id}: complete accuracy {passed}/2");
}

#[test]
fn small_rigid_offset_recovers() {
    let fixed = arch::dental_arch(&arch::ArchSpec::default());
    let accuracy = Accuracy {
        id: "ID02",
        truth: small_truth(),
        tolerance: [0.25, 0.05],
        top1: true,
    };
    let moving = operators::rigid_offset(&operators::resample_density(&fixed, 1.), accuracy.truth);
    let observation = observe(&moving, &fixed, &accuracy, &unsigned());
    assert!(observation.passes(&accuracy) && observation.probe_rms_mm <= 0.06);
}

#[test]
fn thirty_percent_moving_crop() {
    crop_case("ID04");
}

#[test]
fn fifty_percent_moving_crop() {
    crop_case("ID05");
}

#[test]
fn seventy_percent_moving_crop() {
    crop_case("ID06");
}

#[test]
fn offset_crop_centroids_do_not_block() {
    crop_case("ID08");
}

#[test]
fn disconnected_common_islands() {
    crop_case("ID09");
}

#[test]
fn crop_roles_can_be_swapped() {
    let fixed = arch::dental_arch(&arch::ArchSpec::default());
    let remesh = operators::resample_density(&fixed, 1.);
    let mut passed = 0;
    for fraction in [0.3, 0.5, 0.7] {
        let crop = operators::crop_by_area(&remesh, fraction, operators::CropWindow::Centered);
        for truth in [Rigid::IDENTITY, far_truth(7)] {
            let moving = operators::rigid_offset(&crop, truth);
            let accuracy = Accuracy {
                id: "ID07-forward",
                truth,
                tolerance: [0.5, 0.1],
                top1: false,
            };
            let a = observe(&moving, &fixed, &accuracy, &unsigned());
            let inverse = Accuracy {
                id: "ID07-reverse",
                truth: truth.inverse(),
                tolerance: [0.5, 0.1],
                top1: false,
            };
            let b = observe(&fixed, &moving, &inverse, &unsigned());
            let disagreement = a
                .result
                .candidates
                .iter()
                .flat_map(|a| b.result.candidates.iter().map(move |b| (a, b)))
                .map(|(a, b)| {
                    metrics::probe_error(
                        a.pose,
                        b.pose.inverse(),
                        &metrics::analytic_probes(&arch::ArchSpec::default()),
                    )[0]
                })
                .fold(f64::INFINITY, f64::min);
            println!("ID07 fraction={fraction} inverse_disagreement_mm={disagreement}");
            passed +=
                usize::from(a.passes(&accuracy) && b.passes(&inverse) && disagreement <= 0.10);
        }
    }
    assert_eq!(passed, 6, "complete role pairs {passed}/6");
}
