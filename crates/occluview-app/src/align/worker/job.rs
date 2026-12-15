use glam::{DAffine3, DVec3};

use occluview_align::{
    bounds_of, deviation, deviation_colors, deviation_stats, display_map_cancellable, fit_pairs,
    observability, search_alignment, AlignmentInput, CancelFlag, DeviationMap, DeviationStats,
    FitBounds, FitRejection, MeshInput, Observability, SearchControl, Soup, SurfaceIndex,
    MAX_PAIRS,
};
use occluview_geometry::surface::{BuildOutcome, GeometryControl};

use super::{AlignFailure, AlignJob, AlignJobKind, AlignOutcome, MeasureKey, SurfaceKey};

/// Results kept between Measure jobs, each tagged with the inputs it depends on.
#[derive(Default)]
pub(super) struct WorkerCache {
    /// Fixed surface index, rebuilt when its key changes.
    surface: Option<(SurfaceKey, SurfaceIndex)>,
    /// Raw deviation map; the statistics come from it.
    pub(super) measured: Option<(MeasureKey, DeviationMap)>,
    /// Softened display copy; the colors come from it.
    shown: Option<(MeasureKey, DeviationMap)>,
    /// Statistics with the tolerance bits they were computed for.
    summary: Option<(MeasureKey, u64, DeviationStats)>,
    /// Observability estimate for the cached map.
    seen: Option<(MeasureKey, Option<Observability>)>,
}

pub(super) fn run_job(
    job: &AlignJob,
    cancel: &CancelFlag,
    cached: &mut WorkerCache,
) -> AlignOutcome {
    match job.kind {
        AlignJobKind::Align => align_from_pairs(job),
        AlignJobKind::Refine => execute_search(job, cancel),
        AlignJobKind::Measure => measure(job, cancel, cached),
    }
}

fn moving_soup(job: &AlignJob) -> Soup<'_> {
    Soup {
        positions: &job.moving_positions,
        indices: &job.moving_indices,
        mask: job.mask.as_deref().map(Vec::as_slice),
    }
}

fn fixed_soup(job: &AlignJob) -> Soup<'_> {
    Soup {
        positions: &job.fixed_world_positions,
        indices: &job.fixed_indices,
        mask: job.fixed_mask.as_deref().map(Vec::as_slice),
    }
}

fn measure(job: &AlignJob, cancel: &CancelFlag, cached: &mut WorkerCache) -> AlignOutcome {
    let moving = moving_soup(job);

    // Recoloring changes only the display, so reuse the cached map.
    if cached
        .measured
        .as_ref()
        .is_some_and(|(key, _)| *key == job.measure_key)
    {
        return recolor(job, cached);
    }

    let index = match surface_index(&mut cached.surface, job, cancel) {
        Ok(index) => index,
        Err(rejection) => return AlignOutcome::Failed { rejection },
    };

    let map = deviation(moving, index, job.pose, &job.settings.deviation(), cancel);
    if cancel.is_cancelled() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    }
    let seen = observability(moving, index, job.pose, &job.settings.deviation(), cancel);
    if cancel.is_cancelled() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    }
    let Some(shown) = display_map_cancellable(&map, moving, cancel) else {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    };
    if cancel.is_cancelled() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    }
    cached.shown = Some((job.measure_key, shown));
    cached.measured = Some((job.measure_key, map));
    cached.summary = None;
    cached.seen = Some((job.measure_key, seen));
    recolor(job, cached)
}

fn recolor(job: &AlignJob, cached: &mut WorkerCache) -> AlignOutcome {
    let Some((_, map)) = cached.measured.as_ref() else {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    };
    let tolerance = job.settings.tolerance_mm.to_bits();
    let stats = match cached.summary {
        Some((key, at, stats)) if key == job.measure_key && at == tolerance => stats,
        _ => {
            let stats = deviation_stats(map, job.settings.tolerance_mm);
            cached.summary = Some((job.measure_key, tolerance, stats));
            stats
        }
    };
    let seen = cached
        .seen
        .and_then(|(key, seen)| (key == job.measure_key).then_some(seen))
        .flatten();
    // The colors come from the softened display copy; the numbers stay on the raw map.
    let shown = cached
        .shown
        .as_ref()
        .filter(|(key, _)| *key == job.measure_key)
        .map_or(map, |(_, shown)| shown);
    color_outcome(shown, job, stats, seen)
}

/// Turn a finished map into the measured outcome, or refuse it when a summary
/// exists without an observability estimate.
fn color_outcome(
    map: &DeviationMap,
    job: &AlignJob,
    stats: DeviationStats,
    seen: Option<Observability>,
) -> AlignOutcome {
    if stats.summary.is_some() && seen.is_none() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnobservable,
        };
    }
    let ramp = job.settings.ramp();
    AlignOutcome::Measured {
        colors: deviation_colors(map, &ramp),
        stats,
        seen,
        scale_mm: ramp.scale_mm,
    }
}

/// A built fixed-surface index, or the reason the lookup produced none.
///
/// `Empty` means the scan has nothing usable; a `Partial` build, such as a
/// failed allocation, leaves an index unusable for a deviation map.
pub(super) fn surface_outcome(
    outcome: BuildOutcome<SurfaceIndex>,
) -> Result<SurfaceIndex, AlignFailure> {
    match outcome {
        BuildOutcome::Complete(index) => Ok(index),
        BuildOutcome::Empty => Err(AlignFailure::FixedSurfaceMissing),
        BuildOutcome::Partial { .. } => Err(AlignFailure::MeasurementUnavailable),
    }
}

/// Cached fixed-surface index, rebuilt on a key change; a canceled or partial build is dropped.
pub(super) fn surface_index<'a>(
    cached: &'a mut Option<(SurfaceKey, SurfaceIndex)>,
    job: &AlignJob,
    cancel: &CancelFlag,
) -> Result<&'a SurfaceIndex, AlignFailure> {
    if cancel.is_cancelled() {
        return Err(AlignFailure::MeasurementUnavailable);
    }
    if cached.as_ref().is_none_or(|(key, _)| *key != job.measure_key.fixed) {
        let built = surface_outcome(SurfaceIndex::build_controlled(
            fixed_soup(job),
            DAffine3::IDENTITY,
            &GeometryControl::cancellable(cancel.clone()),
        ))?;
        if cancel.is_cancelled() {
            return Err(AlignFailure::MeasurementUnavailable);
        }
        *cached = Some((job.measure_key.fixed, built));
    }
    cached
        .as_ref()
        .map(|(_, index)| index)
        .ok_or(AlignFailure::MeasurementUnavailable)
}

/// Fit the clicked pairs after mapping moving points and normals to world with the authored pose.
fn align_from_pairs(job: &AlignJob) -> AlignOutcome {
    let moving = moving_soup(job);
    if job.pairs.len() > MAX_PAIRS {
        return AlignOutcome::Failed {
            rejection: AlignFailure::Fit(FitRejection::TooManyPairs {
                have: job.pairs.len(),
                max: MAX_PAIRS,
            }),
        };
    }
    let placed = job.authored_pose.as_daffine3();
    let facing = placed.matrix3.inverse().transpose();
    let moving_points: Vec<DVec3> = job
        .pairs
        .iter()
        .map(|pair| placed.transform_point3(pair.moving))
        .collect();
    let fixed_points: Vec<DVec3> = job.pairs.iter().map(|pair| pair.fixed).collect();
    let moving_normals: Vec<DVec3> = job
        .pairs
        .iter()
        .map(|pair| (facing * pair.moving_normal).normalize_or_zero())
        .collect();
    let fixed_normals: Vec<DVec3> = job.pairs.iter().map(|pair| pair.fixed_normal).collect();
    let fixed = fixed_soup(job);
    let Some((moving_center, moving_extent)) = bounds_of(moving) else {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MovingSurfaceMissing,
        };
    };
    let Some((fixed_center, fixed_extent)) = bounds_of(fixed) else {
        return AlignOutcome::Failed {
            rejection: AlignFailure::FixedSurfaceMissing,
        };
    };
    let placed_scale = placed
        .matrix3
        .x_axis
        .length()
        .max(placed.matrix3.y_axis.length())
        .max(placed.matrix3.z_axis.length());
    let bounds = FitBounds {
        moving_center: placed.transform_point3(moving_center),
        moving_extent: moving_extent * placed_scale,
        fixed_center,
        fixed_extent,
    };

    match fit_pairs(
        &moving_points,
        &fixed_points,
        Some((&moving_normals, &fixed_normals)),
        &bounds,
    ) {
        Ok(fit) => AlignOutcome::Aligned {
            correction: fit.rigid,
            rejected: fit.rejected,
        },
        Err(rejection) => AlignOutcome::Failed {
            rejection: AlignFailure::Fit(rejection),
        },
    }
}

/// Best fit: search the full surface from the authored placement; the clicked pairs are not used.
fn execute_search(job: &AlignJob, cancel: &CancelFlag) -> AlignOutcome {
    let input = AlignmentInput {
        moving: MeshInput {
            soup: moving_soup(job),
            world_from_local: job.authored_pose.as_daffine3(),
            revision: job.measure_key.moving.0,
        },
        fixed: MeshInput {
            soup: fixed_soup(job),
            world_from_local: DAffine3::IDENTITY,
            revision: job.measure_key.fixed.geometry,
        },
        landmarks: &[],
        seeds: &[],
    };
    let settings = job.settings.search();
    match search_alignment(
        &input,
        &settings,
        &SearchControl::new(cancel.clone(), settings.wall_limit),
    ) {
        Ok(result) => AlignOutcome::Candidates(result),
        Err(error) => AlignOutcome::InvalidInput(error),
    }
}
