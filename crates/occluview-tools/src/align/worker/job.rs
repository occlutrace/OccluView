//! Align worker job execution: surface and deviation caches, fitting and measurement.

use glam::{DAffine3, DVec3};

use occluview_align::{
    AlignmentInput, CancelFlag, DeviationMap, DeviationStats, FitBounds, FitRejection, MAX_PAIRS,
    MeshInput, Observability, Orientation, SearchControl, Soup, SurfaceIndex, bounds_of,
    deviation_colors, deviation_stats, deviation_stats_by_corner, deviation_with_points,
    display_map_from_points, fit_pairs, observability, observability_by_corner, search_alignment,
};
use occluview_geometry::surface::{BuildOutcome, GeometryControl};

use super::{AlignFailure, AlignJob, AlignJobKind, AlignOutcome, MeasureKey, SurfaceKey};

#[derive(Default)]
pub(super) struct WorkerCache {
    surface: Option<(SurfaceKey, SurfaceIndex)>,
    pub(super) measured: Option<(MeasureKey, DeviationMap)>,
    shown: Option<(MeasureKey, DeviationMap)>,
    summary: Option<(MeasureKey, u64, DeviationStats)>,
    seen: Option<(MeasureKey, Option<Observability>)>,
}

#[cfg(test)]
impl WorkerCache {
    pub(super) fn holds_surface(&self, key: SurfaceKey) -> bool {
        self.surface.as_ref().is_some_and(|(held, _)| *held == key)
    }
}

pub(super) fn run_job(
    job: &AlignJob,
    cancel: &CancelFlag,
    cached: &mut WorkerCache,
) -> AlignOutcome {
    let started = std::time::Instant::now();
    let outcome = match job.kind {
        AlignJobKind::Align => align_from_pairs(job),
        AlignJobKind::Refine => search_and_index(job, cancel, &mut cached.surface),
        AlignJobKind::Measure => measure(job, cancel, cached),
    };
    let elapsed_ms = started.elapsed().as_millis();
    tracing::info!(kind = ?job.kind, elapsed_ms, "align job finished");
    outcome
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

    let (map, points) =
        deviation_with_points(moving, index, job.pose, &job.settings.deviation(), cancel);
    if cancel.is_cancelled() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    }
    let observe = if job.moving_welded {
        observability_by_corner
    } else {
        observability
    };
    // Each of the three only reads the raw map, so they run at once.
    let (seen, (shown, stats)) = rayon::join(
        || observe(moving, index, job.pose, &job.settings.deviation(), cancel),
        || {
            rayon::join(
                || display_map_from_points(&map, moving, points.as_ref(), cancel),
                || summarize(job, &map),
            )
        },
    );
    let Some(shown) = shown else {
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
    cached.summary = Some((job.measure_key, job.settings.tolerance_mm.to_bits(), stats));
    cached.seen = Some((job.measure_key, seen));
    recolor(job, cached)
}

fn summarize(job: &AlignJob, map: &DeviationMap) -> DeviationStats {
    if job.moving_welded {
        deviation_stats_by_corner(map, &job.moving_indices, job.settings.tolerance_mm)
    } else {
        deviation_stats(map, job.settings.tolerance_mm)
    }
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
            let stats = summarize(job, map);
            cached.summary = Some((job.measure_key, tolerance, stats));
            stats
        }
    };
    let seen = cached
        .seen
        .and_then(|(key, seen)| (key == job.measure_key).then_some(seen))
        .flatten();
    let shown = cached
        .shown
        .as_ref()
        .filter(|(key, _)| *key == job.measure_key)
        .map_or(map, |(_, shown)| shown);
    color_outcome(shown, job, stats, seen)
}

/// Turn a finished map into the measured outcome, refusing a summary without an
/// observability estimate.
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

pub(super) fn surface_outcome(
    outcome: BuildOutcome<SurfaceIndex>,
) -> Result<SurfaceIndex, AlignFailure> {
    match outcome {
        BuildOutcome::Complete(index) => Ok(index),
        BuildOutcome::Empty => Err(AlignFailure::FixedSurfaceMissing),
        BuildOutcome::Partial { .. } => Err(AlignFailure::MeasurementUnavailable),
    }
}

pub(super) fn surface_index<'a>(
    cached: &'a mut Option<(SurfaceKey, SurfaceIndex)>,
    job: &AlignJob,
    cancel: &CancelFlag,
) -> Result<&'a SurfaceIndex, AlignFailure> {
    if cancel.is_cancelled() {
        return Err(AlignFailure::MeasurementUnavailable);
    }
    if cached
        .as_ref()
        .is_none_or(|(key, _)| *key != job.measure_key.fixed)
    {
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
    // The fit turns the moving normals onto these; surfaces that face each other are opposed.
    let target_normals: Vec<DVec3> = job
        .pairs
        .iter()
        .map(|pair| match job.settings.orientation {
            Orientation::Inverted => -pair.fixed_normal,
            Orientation::Match | Orientation::Ignored => pair.fixed_normal,
        })
        .collect();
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
        Some((&moving_normals, &target_normals)),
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

/// A map follows every fit, and the fixed surface it reads does not depend on the pose, so that
/// surface is indexed while the search runs. A failure here is reported by the measurement.
fn search_and_index(
    job: &AlignJob,
    cancel: &CancelFlag,
    surface: &mut Option<(SurfaceKey, SurfaceIndex)>,
) -> AlignOutcome {
    rayon::join(
        || execute_search(job, cancel),
        || surface_index(surface, job, cancel).is_ok(),
    )
    .0
}

/// Search the full surface from the authored placement. Clicked pairs are not used.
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
    let mut settings = job.settings.search();
    // The surface indexed beside the search takes some of its cores; the deadline allows for it.
    settings.wall_limit += settings.wall_limit / 2;
    match search_alignment(
        &input,
        &settings,
        &SearchControl::new(cancel.clone(), settings.wall_limit),
    ) {
        Ok(result) => AlignOutcome::Candidates(result),
        Err(error) => AlignOutcome::InvalidInput(error),
    }
}
