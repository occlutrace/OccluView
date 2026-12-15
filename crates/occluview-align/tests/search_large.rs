//! Whole-scan search on synthetic meshes: a correctness check and an opt-in benchmark.
#![expect(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::print_stdout,
    reason = "fixtures unwrap results, coordinates narrow to f32, and the benchmark prints"
)]
mod support;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use glam::{DAffine3, DQuat, DVec3};
use serde::Deserialize;
use serde_json::json;

use occluview_align::{
    search_alignment, CancelFlag, Completion, Confidence, PointPair, Rigid, SearchControl,
    SearchSettings,
};

use support::{
    alignment_input, arch, identity::request_sha256, metrics, operators, SyntheticMesh,
};

/// Triangle-count lower bound and expected `original_surface_exact` per case;
/// the larger scan exceeds the surface memory allowance and is searched on sampled clouds.
const LARGE_SCAN_CASES: [(usize, bool); 2] = [(300_000, true), (1_200_000, false)];

/// Wall allowance for every search in this target. A safety timeout, not a performance budget.
const TEST_SEARCH_SAFETY_ALLOWANCE: Duration = Duration::from_secs(600);

const BENCH_WARMUP_RUNS: usize = 1;

const BENCH_REPETITIONS: usize = 5;

const BENCH_CONTEXT_VAR: &str = "OCCLUVIEW_BENCH_CONTEXT";

fn truth_pose() -> Rigid {
    Rigid::new(
        DQuat::from_axis_angle(DVec3::new(0.4, 0.1, -0.9).normalize(), 2.6),
        DVec3::new(-17., 9., 12.),
    )
}

/// Each triangle cut into four at its edge middles; new midpoint parameters are zero.
fn quartered(mesh: &SyntheticMesh) -> SyntheticMesh {
    let mut out = mesh.clone();
    out.triangles.clear();
    out.region_ids.clear();
    let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
    let mut middle = |a: u32, b: u32, out: &mut SyntheticMesh| {
        *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
            let point = (mesh.point(a as usize) + mesh.point(b as usize)) * 0.5;
            out.positions
                .extend(point.to_array().map(|value| value as f32));
            out.parameters.push([0.; 2]);
            (out.positions.len() / 3 - 1) as u32
        })
    };
    for (t, &region) in mesh
        .triangles
        .as_chunks::<3>()
        .0
        .iter()
        .zip(&mesh.region_ids)
    {
        let [a, b, c] = *t;
        let (ab, bc, ca) = (
            middle(a, b, &mut out),
            middle(b, c, &mut out),
            middle(c, a, &mut out),
        );
        out.triangles
            .extend([a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
        out.region_ids.extend([region; 4]);
    }
    out
}

fn grow_to(mesh: &mut SyntheticMesh, least: usize) {
    while mesh.triangles.len() / 3 < least {
        let grown = quartered(mesh);
        *mesh = grown;
    }
}

fn large_scan(least: usize, fixed: &mut SyntheticMesh) -> (SyntheticMesh, Rigid, Vec<DVec3>) {
    grow_to(fixed, least);
    let truth = truth_pose();
    let moving = operators::rigid_offset(fixed, truth);
    let probes = (0..moving.positions.len() / 3)
        .step_by(977)
        .map(|i| moving.point(i))
        .collect();
    (moving, truth, probes)
}

fn safety_settings() -> SearchSettings {
    SearchSettings {
        wall_limit: TEST_SEARCH_SAFETY_ALLOWANCE,
        ..SearchSettings::default()
    }
}

fn safety_control() -> SearchControl {
    SearchControl::new(CancelFlag::new(), TEST_SEARCH_SAFETY_ALLOWANCE)
}

#[test]
fn large_scans_are_searched_whole() {
    let mut fixed = arch::dental_arch(&arch::ArchSpec::default());
    for (least, exact) in LARGE_SCAN_CASES {
        let (moving, truth, probes) = large_scan(least, &mut fixed);
        let result = search_alignment(
            &alignment_input(moving.soup(), fixed.soup()),
            &safety_settings(),
            &safety_control(),
        )
        .unwrap();
        let best = &result.candidates[0];
        let error = metrics::probe_error(best.pose, truth, &probes);
        println!(
            "triangles={} completion={:?} class={:?} reasons={:?} gap={:?} probe_rms_mm={}",
            fixed.triangles.len() / 3,
            result.completion,
            best.confidence,
            best.reasons,
            best.evidence.rival_gap,
            error[0]
        );
        assert_eq!(result.completion, Completion::Complete);
        assert_eq!(best.evidence.original_surface_exact, [exact; 2]);
        assert_eq!(best.confidence, Confidence::Verified);
        assert!(error[0] < 0.01, "{error:?}");
    }
}

#[test]
fn request_sha256_changes_with_each_input_field() {
    let plane = arch::plane();
    let base = alignment_input(plane.soup(), plane.soup());
    let digest = request_sha256(&base);
    assert_eq!(digest.len(), 64);

    let mut shifted = plane.clone();
    for p in shifted.positions.as_chunks_mut::<3>().0 {
        p[0] += 1.;
    }
    assert_ne!(
        request_sha256(&alignment_input(plane.soup(), shifted.soup())),
        digest
    );

    let mut reordered = plane.clone();
    reordered.triangles.swap(1, 2);
    assert_ne!(
        request_sha256(&alignment_input(plane.soup(), reordered.soup())),
        digest
    );

    let mask = [0u8; 3];
    let mut masked = alignment_input(plane.soup(), plane.soup());
    masked.moving.soup.mask = Some(&mask);
    assert_ne!(request_sha256(&masked), digest);

    let mut moved = alignment_input(plane.soup(), plane.soup());
    moved.moving.world_from_local = DAffine3::from_translation(DVec3::new(1., 0., 0.));
    assert_ne!(request_sha256(&moved), digest);

    let mut revised = alignment_input(plane.soup(), plane.soup());
    revised.fixed.revision = 3;
    assert_ne!(request_sha256(&revised), digest);

    let landmark = [PointPair {
        moving_local: DVec3::ZERO,
        fixed_local: DVec3::ZERO,
        normals_local: None,
    }];
    let mut with_landmark = alignment_input(plane.soup(), plane.soup());
    with_landmark.landmarks = &landmark;
    assert_ne!(request_sha256(&with_landmark), digest);

    let shifted_landmark = [PointPair {
        fixed_local: DVec3::new(1., 0., 0.),
        ..landmark[0]
    }];
    let mut with_shifted_landmark = alignment_input(plane.soup(), plane.soup());
    with_shifted_landmark.landmarks = &shifted_landmark;
    assert_ne!(
        request_sha256(&with_shifted_landmark),
        request_sha256(&with_landmark)
    );

    let landmark_normals = [PointPair {
        normals_local: Some([DVec3::X, DVec3::Y]),
        ..landmark[0]
    }];
    let mut with_normals = alignment_input(plane.soup(), plane.soup());
    with_normals.landmarks = &landmark_normals;
    assert_ne!(request_sha256(&with_normals), request_sha256(&with_landmark));

    let seeds = [Rigid::IDENTITY];
    let mut with_seed = alignment_input(plane.soup(), plane.soup());
    with_seed.seeds = &seeds;
    let seed_digest = request_sha256(&with_seed);
    assert_ne!(seed_digest, digest);

    let moved_seed = [Rigid {
        translation: DVec3::new(1., 0., 0.),
        ..Rigid::IDENTITY
    }];
    let mut with_moved_seed = alignment_input(plane.soup(), plane.soup());
    with_moved_seed.seeds = &moved_seed;
    assert_ne!(request_sha256(&with_moved_seed), seed_digest);

    let mut positive = arch::plane();
    positive.positions.fill(0.0);
    let mut negative = positive.clone();
    negative.positions.fill(-0.0);
    assert_ne!(
        request_sha256(&alignment_input(negative.soup(), plane.soup())),
        request_sha256(&alignment_input(positive.soup(), plane.soup()))
    );
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BenchMachine {
    cpu: String,
    ram_bytes: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BenchBuild {
    profile: String,
    toolchain: String,
    features: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BenchTarget {
    arch: String,
    os: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BenchContext {
    machine: BenchMachine,
    build: BenchBuild,
    source_sha: String,
    target: BenchTarget,
}

fn is_full_source_sha(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn read_context() -> BenchContext {
    let raw = std::env::var(BENCH_CONTEXT_VAR).unwrap_or_default();
    assert!(
        !raw.trim().is_empty(),
        "manual benchmark context is not declared: set {BENCH_CONTEXT_VAR} to the JSON \
         object documented on large_scan_search_benchmark"
    );
    let context: BenchContext = serde_json::from_str(&raw)
        .expect("manual benchmark context is not valid JSON for the documented shape");
    assert!(
        !context.machine.cpu.trim().is_empty(),
        "manual benchmark context.machine.cpu is empty"
    );
    assert!(
        context.machine.ram_bytes > 0,
        "manual benchmark context.machine.ram_bytes must be positive"
    );
    assert!(
        !context.build.profile.trim().is_empty(),
        "manual benchmark context.build.profile is empty"
    );
    assert!(
        !context.build.toolchain.trim().is_empty(),
        "manual benchmark context.build.toolchain is empty"
    );
    assert!(
        is_full_source_sha(&context.source_sha),
        "manual benchmark context.source_sha must be a full lowercase 40-character revision"
    );
    assert_eq!(
        context.target.arch,
        std::env::consts::ARCH,
        "manual benchmark context.target.arch does not match the actual compile target"
    );
    assert_eq!(
        context.target.os,
        std::env::consts::OS,
        "manual benchmark context.target.os does not match the actual compile target"
    );
    context
}

fn print_benchmark_header(
    context: &BenchContext,
    available_parallelism: usize,
    rayon_current_num_threads: usize,
) {
    let triangle_targets = LARGE_SCAN_CASES.map(|(least, _)| least);
    println!(
        "{}",
        json!({
            "benchmark": "search_large",
            "declared": {
                "machine": {
                    "cpu": context.machine.cpu,
                    "ram_bytes": context.machine.ram_bytes,
                },
                "build": {
                    "profile": context.build.profile,
                    "toolchain": context.build.toolchain,
                    "features": context.build.features,
                },
                "source_sha": context.source_sha,
                "target": {
                    "arch": context.target.arch,
                    "os": context.target.os,
                },
            },
            "derived": {
                "debug_assertions": cfg!(debug_assertions),
                "target_arch": std::env::consts::ARCH,
                "target_os": std::env::consts::OS,
                "backend": "cpu-rayon",
                "available_parallelism": available_parallelism,
                "rayon_current_num_threads": rayon_current_num_threads,
            },
            "method": {
                "corpus": "synthetic-quartered-dental-arch",
                "warmup_runs": BENCH_WARMUP_RUNS,
                "repetitions": BENCH_REPETITIONS,
                "triangle_targets": triangle_targets,
            },
        })
    );
}

/// Manual whole-scan benchmark over the correctness corpora.
/// `OCCLUVIEW_BENCH_CONTEXT` is JSON with the exact fields `machine` (`cpu`,
/// `ram_bytes`), `build` (`profile`, `toolchain`, `features`), `source_sha` and
/// `target` (`arch`, `os`), checked by `read_context` with unknown fields denied.
/// ```text
/// cargo test -p occluview-align --release --test search_large -- --ignored --nocapture large_scan_search_benchmark
/// ```
#[test]
#[ignore = "manual perf benchmark: set OCCLUVIEW_BENCH_CONTEXT, then run with --ignored --nocapture"]
fn large_scan_search_benchmark() {
    let context = read_context();
    let available_parallelism =
        std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let rayon_current_num_threads = rayon::current_num_threads();
    print_benchmark_header(&context, available_parallelism, rayon_current_num_threads);
    let mut fixed = arch::dental_arch(&arch::ArchSpec::default());
    for (least, _) in LARGE_SCAN_CASES {
        let (moving, truth, probes) = large_scan(least, &mut fixed);
        let input = alignment_input(moving.soup(), fixed.soup());
        let request_digest = request_sha256(&input);
        for _ in 0..BENCH_WARMUP_RUNS {
            drop(search_alignment(&input, &safety_settings(), &safety_control()).unwrap());
        }
        for repetition in 0..BENCH_REPETITIONS {
            let started = Instant::now();
            let result = search_alignment(&input, &safety_settings(), &safety_control()).unwrap();
            let wall = started.elapsed();
            assert_eq!(
                result.completion,
                Completion::Complete,
                "benchmark search did not complete"
            );
            let best = &result.candidates[0];
            let error = metrics::probe_error(best.pose, truth, &probes);
            let settings = &result.provenance.settings;
            println!(
                "{}",
                json!({
                    "benchmark": "search_large",
                    "corpus": "synthetic-quartered-dental-arch",
                    "request_sha256": request_digest,
                    "repetition": repetition,
                    "triangles": {
                        "moving": moving.triangles.len() / 3,
                        "fixed": fixed.triangles.len() / 3,
                    },
                    "vertices": {
                        "moving": moving.positions.len() / 3,
                        "fixed": fixed.positions.len() / 3,
                    },
                    "wall_ms": wall.as_secs_f64() * 1e3,
                    "work": {
                        "elapsed_ms": result.work.elapsed.as_secs_f64() * 1e3,
                        "examined_poses": result.work.examined_poses,
                        "retained_poses": result.work.retained_poses,
                        "iterations": result.work.iterations,
                        "families": result.work.families.iter().map(|family| json!({
                            "origin": format!("{:?}", family.family),
                            "examined": family.examined,
                            "retained": family.retained,
                        })).collect::<Vec<_>>(),
                    },
                    "settings": {
                        "normal_policy": format!("{:?}", settings.normal_policy),
                        "profile": format!("{:?}", settings.profile),
                        "top_k": settings.top_k,
                        "reference_regions": format!("{:?}", settings.reference_regions),
                        "wall_limit_ms": settings.wall_limit.as_secs_f64() * 1e3,
                    },
                    "provenance": {
                        "threshold_set_id": result.provenance.threshold_set_id,
                        "algorithm_version": result.provenance.algorithm_version,
                        "input_revisions": result.provenance.input_revisions,
                        "masked": result.provenance.masked,
                    },
                    "quality": {
                        "completion": format!("{:?}", result.completion),
                        "confidence": format!("{:?}", best.confidence),
                        "original_surface_exact": best.evidence.original_surface_exact,
                        "probe_rms_mm": error[0],
                        "probe_max_mm": error[1],
                        "rival_gap": format!("{:?}", best.evidence.rival_gap),
                    },
                })
            );
        }
    }
}
