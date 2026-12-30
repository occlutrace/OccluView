//! Deviation statistics in millimeters; the summary is `None` below the minimum measured count.

use rayon::prelude::*;

use super::{DeviationMap, DeviationStats, DeviationSummary, MIN_MEASURED, Unmeasured, Validity};

/// Statistics over one map in millimeters; `within_tolerance` counts `|value| <= tolerance_mm`
/// and `summary` is `None` below [`MIN_MEASURED`].
#[must_use]
pub fn deviation_stats(map: &DeviationMap, tolerance_mm: f64) -> DeviationStats {
    let mut values: Vec<f64> = map
        .signed_mm
        .iter()
        .zip(&map.validity)
        .filter(|(value, state)| **state == Validity::Measured && value.is_finite())
        .map(|(value, _)| f64::from(*value))
        .collect();
    let measured = u32::try_from(values.len()).unwrap_or(u32::MAX);
    let unmeasured = count_unmeasured(map);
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

fn count_unmeasured(map: &DeviationMap) -> Unmeasured {
    let mut count = map.validity.iter().enumerate().fold(
        Unmeasured::default(),
        |mut count, (vertex, state)| {
            match state {
                Validity::Measured => {
                    if !map
                        .signed_mm
                        .get(vertex)
                        .is_some_and(|value| value.is_finite())
                    {
                        count.unusable = count.unusable.saturating_add(1);
                    }
                }
                Validity::Excluded => count.excluded = count.excluded.saturating_add(1),
                Validity::OutOfReach | Validity::BeyondBorder => {
                    count.out_of_reach = count.out_of_reach.saturating_add(1);
                }
                Validity::DegenerateNormal | Validity::NonFinite => {
                    count.unusable = count.unusable.saturating_add(1);
                }
            }
            count
        },
    );
    let unpaired =
        u32::try_from(map.signed_mm.len().saturating_sub(map.validity.len())).unwrap_or(u32::MAX);
    count.unusable = count.unusable.saturating_add(unpaired);
    count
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
