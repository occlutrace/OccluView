//! Deviation statistics in millimeters; the summary is `None` below the minimum measured count.

use rayon::prelude::*;

use super::{DeviationMap, DeviationStats, DeviationSummary, MIN_MEASURED, Unmeasured, Validity};

/// Statistics over one map in millimeters; `within_tolerance` counts `|value| <= tolerance_mm`
/// and `summary` is `None` below [`MIN_MEASURED`].
#[must_use]
pub fn deviation_stats(map: &DeviationMap, tolerance_mm: f64) -> DeviationStats {
    let unpaired = map.signed_mm.len().saturating_sub(map.validity.len());
    stats_over(map, 0..map.validity.len(), unpaired, tolerance_mm)
}

/// [`deviation_stats`] for a welded mesh, weighted as over the unwelded soup of the same
/// triangles: one entry per corner in `corners`.
#[must_use]
pub fn deviation_stats_by_corner(
    map: &DeviationMap,
    corners: &[u32],
    tolerance_mm: f64,
) -> DeviationStats {
    let vertices = corners.iter().map(|&vertex| vertex as usize);
    stats_over(map, vertices, 0, tolerance_mm)
}

fn stats_over(
    map: &DeviationMap,
    vertices: impl Iterator<Item = usize> + Clone,
    unpaired: usize,
    tolerance_mm: f64,
) -> DeviationStats {
    let finite = |vertex: usize| {
        map.signed_mm
            .get(vertex)
            .copied()
            .filter(|value| value.is_finite())
    };
    let state = |vertex: usize| map.validity.get(vertex).copied();
    let mut values: Vec<f64> = vertices
        .clone()
        .filter(|&vertex| state(vertex) == Some(Validity::Measured))
        .filter_map(|vertex| finite(vertex).map(f64::from))
        .collect();
    let measured = u32::try_from(values.len()).unwrap_or(u32::MAX);
    let mut unmeasured = vertices.fold(Unmeasured::default(), |mut count, vertex| {
        match state(vertex) {
            Some(Validity::Measured) => {
                if finite(vertex).is_none() {
                    count.unusable = count.unusable.saturating_add(1);
                }
            }
            Some(Validity::Excluded) => count.excluded = count.excluded.saturating_add(1),
            Some(Validity::OutOfReach | Validity::BeyondBorder) => {
                count.out_of_reach = count.out_of_reach.saturating_add(1);
            }
            Some(Validity::DegenerateNormal | Validity::NonFinite) | None => {
                count.unusable = count.unusable.saturating_add(1);
            }
        }
        count
    });
    let unpaired = u32::try_from(unpaired).unwrap_or(u32::MAX);
    unmeasured.unusable = unmeasured.unusable.saturating_add(unpaired);
    if measured < MIN_MEASURED {
        return DeviationStats {
            measured,
            unmeasured,
            summary: None,
        };
    }
    let summary = summarize_measured(&mut values, tolerance_mm);
    DeviationStats {
        measured,
        unmeasured,
        summary: Some(summary),
    }
}

fn summarize_measured(values: &mut [f64], tolerance_mm: f64) -> DeviationSummary {
    #[allow(
        clippy::cast_precision_loss,
        reason = "measured count fits f64 exactly"
    )]
    let count = values.len() as f64;
    let inside = values
        .iter()
        .filter(|value| value.abs() <= tolerance_mm)
        .count();
    let mean_abs = values.iter().map(|value| value.abs()).sum::<f64>() / count;
    let rms = (values.iter().map(|value| value * value).sum::<f64>() / count).sqrt();

    let mut magnitudes: Vec<f64> = values.iter().map(|value| value.abs()).collect();
    magnitudes.par_sort_unstable_by(f64::total_cmp);
    values.par_sort_unstable_by(f64::total_cmp);
    let middle = values.len() / 2;
    let median = if values.len().is_multiple_of(2) {
        values[middle - 1].midpoint(values[middle])
    } else {
        values[middle]
    };
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "count is at most the measured vertex count and the rank is positive"
    )]
    let p95_index = (count * 0.95).ceil() as usize;

    DeviationSummary {
        #[allow(
            clippy::cast_precision_loss,
            reason = "measured count fits f64 exactly"
        )]
        within_tolerance: inside as f64 / count,
        mean_abs,
        rms,
        median,
        p95: magnitudes
            .get(p95_index.clamp(1, magnitudes.len()) - 1)
            .copied()
            .unwrap_or(0.0),
        max_abs: magnitudes.last().copied().unwrap_or(0.0),
    }
}
