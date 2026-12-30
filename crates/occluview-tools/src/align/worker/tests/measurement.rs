//! Align worker measurement, cache and surface tests.

use super::*;

#[test]
fn cancelled_index_build_does_not_publish_and_retry_can_reuse_it() {
    let mut job = line_measure_job(0);
    let cancelled = CancelFlag::new();
    cancelled.cancel();
    let mut cache = None;
    assert!(surface_index(&mut cache, &job, &cancelled).is_err());
    assert!(cache.is_none());

    let first = CancelFlag::new();
    let index = surface_index(&mut cache, &job, &first).expect("fixed surface");
    assert!(index.query_control().is_none());
    first.cancel();
    job.fixed_world_positions = Arc::new(Vec::new());
    job.fixed_indices = Arc::new(Vec::new());
    let next = CancelFlag::new();
    let reused = surface_index(&mut cache, &job, &next).expect("fresh lifetime");
    assert!(reused.query_control().is_none());
}

#[test]
fn a_stopped_index_build_is_not_reported_as_a_missing_surface() {
    assert!(matches!(
        surface_outcome(BuildOutcome::<SurfaceIndex>::Empty),
        Err(AlignFailure::FixedSurfaceMissing)
    ));
    assert!(matches!(
        surface_outcome(BuildOutcome::<SurfaceIndex>::Partial {
            reason: GeometryStop::ResourceLimit,
        }),
        Err(AlignFailure::MeasurementUnavailable)
    ));
}

#[test]
fn only_the_settings_that_change_the_distances_change_the_key() {
    let base = measure_key_fixture();

    let mut moved = measure_key_fixture();
    moved.moving.1 = 99;
    assert_ne!(base, moved, "moving the scan changes what is measured");

    let mut reached = measure_key_fixture();
    reached.influence_radius_bits = 2.0_f64.to_bits();
    assert_ne!(base, reached, "the reach changes what is measured");

    let mut masked = measure_key_fixture();
    masked.mask = 1;
    assert_ne!(base, masked, "the mask changes what is measured");

    let mut facing = measure_key_fixture();
    facing.orientation = Orientation::Inverted;
    assert_ne!(base, facing, "facing changes the sign of every distance");
}

fn tilted_sheet_deviation_map(offset_mm: f32) -> occluview_align::DeviationMap {
    let (fixed_positions, fixed_indices) = fixed_sheet();
    let index = SurfaceIndex::build(Soup {
        positions: &fixed_positions,
        indices: &fixed_indices,
        mask: None,
    })
    .expect("a fixed surface");
    let (moving_positions, moving_indices) = tilted_sheet(offset_mm);
    deviation(
        Soup {
            positions: &moving_positions,
            indices: &moving_indices,
            mask: None,
        },
        &index,
        Rigid::default(),
        &DeviationSettings {
            influence_radius_mm: 5.0,
            orientation: Orientation::Match,
        },
        &CancelFlag::new(),
    )
}

fn assert_transition_colors_match_legend(
    colors: &[[u8; 4]],
    signed_mm: &[f32],
    ramp: &RampSettings,
) {
    let nominal = colors[0];
    let farthest = colors
        .iter()
        .zip(signed_mm)
        .max_by(|left, right| {
            left.1
                .partial_cmp(right.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(color, _)| *color)
        .expect("a farthest vertex");
    assert!(
        nominal[1] > nominal[0] && nominal[1] > nominal[2],
        "a vertex sitting on the surface must read nominal green, got {nominal:?}"
    );
    assert!(
        farthest[0] > farthest[1] && farthest[0] > farthest[2],
        "a 0.30 mm standoff must read hot, got {farthest:?}"
    );
    let distinct: std::collections::BTreeSet<[u8; 4]> = colors.iter().copied().collect();
    assert!(
        distinct.len() > 8,
        "the map came out in {} colours instead of a transition",
        distinct.len()
    );

    for (color, value) in colors.iter().zip(signed_mm) {
        let (_, legend) = (0..LEGEND_STEPS)
            .map(|step| {
                let at = legend_value_mm(step, LEGEND_STEPS, ramp.mode, ramp.scale_mm);
                ((at - f64::from(*value)).abs(), ramp_color(at, ramp))
            })
            .min_by(|left, right| {
                left.0
                    .partial_cmp(&right.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .expect("a legend step");
        for channel in 0..3 {
            let surface = i32::from(color[channel]);
            let bar = i32::from(legend[channel]);
            assert!(
                (surface - bar).abs() <= 24,
                "a vertex measured at {value:.3} mm is painted {color:?} but the legend \
                 shows {legend:?} at that distance"
            );
        }
    }
}

#[test]
fn a_real_third_of_a_millimetre_shows_a_transition_the_legend_agrees_with() {
    let map = tilted_sheet_deviation_map(0.30);

    let stats = deviation_stats(&map, 0.2);
    assert_eq!(
        stats.unmeasured.total(),
        0,
        "every vertex had surface within reach"
    );
    let summary = stats
        .summary
        .expect("the 21 x 21 tilted sheet clears MIN_MEASURED");
    assert!(
        (summary.p95 - 0.30).abs() < 0.02,
        "the geometry does not carry the offset it was built with: p95 {:.3}",
        summary.p95
    );

    let ramp = RampSettings {
        min_mm: 0.0,
        scale_mm: suggested_scale_mm(&stats),
        tolerance_mm: 0.05,
        bands: None,
        mode: RampMode::Signed,
    };
    let colors = deviation_colors(&map, &ramp);
    assert_transition_colors_match_legend(&colors, &map.signed_mm, &ramp);
}

#[test]
fn worker_does_not_authorize_a_rank_deficient_refinement() {
    let mut job = measure_job(0);
    job.kind = AlignJobKind::Refine;
    let cancel = CancelFlag::new();
    let mut cache = WorkerCache::default();

    let outcome = run_job(&job, &cancel, &mut cache);

    assert!(
        matches!(
            outcome,
            AlignOutcome::Candidates(ref result)
                if !result.candidates.is_empty()
                    && result.candidates.iter().all(|candidate| matches!(
                        candidate.confidence,
                        Confidence::Weak | Confidence::Ambiguous
                    ))
        ),
        "rank-deficient evidence remains a reviewable uncertain pose"
    );
}

#[test]
fn numeric_range_edits_recolour_the_cached_map() {
    let cancel = CancelFlag::new();
    let mut cache = WorkerCache::default();

    let mut job = observable_measure_job(0);
    match run_job(&job, &cancel, &mut cache) {
        AlignOutcome::Measured { .. } => {}
        _ => panic!("the fixture must land a real measurement first"),
    }
    let map_ptr_before = cache
        .measured
        .as_ref()
        .expect("the measurement is cached")
        .1
        .signed_mm
        .as_ptr();

    job.settings.scale_mm *= 0.5;
    job.settings.min_display_mm = job.settings.scale_mm * 0.1;

    match run_job(&job, &cancel, &mut cache) {
        AlignOutcome::Measured { .. } => {}
        _ => panic!("a display change must re-colour, not fail"),
    }
    let map_ptr_after = cache
        .measured
        .as_ref()
        .expect("still cached")
        .1
        .signed_mm
        .as_ptr();
    assert_eq!(
        map_ptr_before, map_ptr_after,
        "a numeric-range edit must reuse the measured map instead of recomputing it"
    );
}

#[test]
fn a_recolour_is_refused_when_the_measurement_identity_changed() {
    let cancel = CancelFlag::new();
    let mut cache = WorkerCache::default();

    let mut job = observable_measure_job(0);
    let _ = run_job(&job, &cancel, &mut cache);
    let before = cache.measured.as_ref().expect("cached").0.moving.1;

    job.measure_key.moving.1 = before + 1;
    let outcome = run_job(&job, &cancel, &mut cache);
    match outcome {
        AlignOutcome::Measured { .. } => {}
        _ => panic!("a re-measure must still produce a map"),
    }
    let after = cache.measured.as_ref().expect("re-cached").0.moving.1;
    assert_eq!(
        after,
        before + 1,
        "the map must be re-measured against the new identity, not reused"
    );
}

#[test]
fn a_line_measurement_with_a_summary_is_rejected_as_unobservable() {
    let cancel = CancelFlag::new();
    let mut cache = WorkerCache::default();

    let outcome = run_job(&line_measure_job(0), &cancel, &mut cache);

    assert!(matches!(
        outcome,
        AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnobservable
        }
    ));
}

#[test]
fn a_weakly_observable_surface_still_produces_its_map() {
    let cancel = CancelFlag::new();
    let mut cache = WorkerCache::default();

    let positions = cylinder_positions(5.0, 24.0, 96, 40);
    let indices = cylinder_indices(96, 40);
    let fixed_key = SurfaceKey {
        geometry: 31,
        pose: 32,
        markings: 0,
    };
    let job = identical_scan_measure_job(
        0,
        positions,
        indices,
        MeasureKey {
            moving: (33, 34),
            fixed: fixed_key,
            mask: 0,
            influence_radius_bits: 2.0_f64.to_bits(),
            orientation: Orientation::Match,
        },
    );

    let outcome = run_job(&job, &cancel, &mut cache);

    match outcome {
        AlignOutcome::Measured { seen, stats, .. } => {
            assert!(seen.is_some_and(|seen| seen.has_blind_direction()));
            assert!(stats.summary.is_some());
        }
        _ => {
            panic!("a measurable surface must still be measured, however blind one of its modes is")
        }
    }
}

#[test]
fn a_fit_indexes_the_fixed_surface_for_the_map_that_follows() {
    let job = AlignJob {
        kind: AlignJobKind::Refine,
        ..observable_measure_job(0)
    };
    let mut cached = WorkerCache::default();

    let _fit = run_job(&job, &CancelFlag::new(), &mut cached);

    assert!(cached.holds_surface(job.measure_key.fixed));
}
