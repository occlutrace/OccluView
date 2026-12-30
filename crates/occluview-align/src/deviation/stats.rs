//! Deviation statistics in millimeters; the summary is `None` below the minimum measured count.

use std::convert::identity;

use rayon::prelude::*;

use super::{DeviationMap, DeviationStats, DeviationSummary, MIN_MEASURED, Unmeasured, Validity};

/// Statistics over one map in millimeters; `within_tolerance` counts `|value| <= tolerance_mm`
/// and `summary` is `None` below [`MIN_MEASURED`].
#[must_use]
pub fn deviation_stats(map: &DeviationMap, tolerance_mm: f64) -> DeviationStats {
    let unpaired = map.signed_mm.len().saturating_sub(map.validity.len());
    let vertices = (0..map.validity.len()).into_par_iter();
    stats_over(map, vertices, unpaired, tolerance_mm)
}

/// [`deviation_stats`] for a welded mesh, weighted as over the unwelded soup of the same
/// triangles: one entry per corner in `corners`.
#[must_use]
pub fn deviation_stats_by_corner(
    map: &DeviationMap,
    corners: &[u32],
    tolerance_mm: f64,
) -> DeviationStats {
    let vertices = corners.par_iter().map(|&vertex| vertex as usize);
    stats_over(map, vertices, 0, tolerance_mm)
}

/// The finite measured value at `vertex`, or the count it adds to.
fn reading(map: &DeviationMap, vertex: usize) -> Result<f32, Unmeasured> {
    let mut count = Unmeasured::default();
    match map.validity.get(vertex) {
        Some(Validity::Measured) => {
            if let Some(&value) = map.signed_mm.get(vertex).filter(|value| value.is_finite()) {
                return Ok(value);
            }
            count.unusable = 1;
        }
        Some(Validity::Excluded) => count.excluded = 1,
        Some(Validity::OutOfReach | Validity::BeyondBorder) => count.out_of_reach = 1,
        Some(Validity::DegenerateNormal | Validity::NonFinite) | None => count.unusable = 1,
    }
    Err(count)
}

fn both(left: Unmeasured, right: Unmeasured) -> Unmeasured {
    Unmeasured {
        excluded: left.excluded.saturating_add(right.excluded),
        out_of_reach: left.out_of_reach.saturating_add(right.out_of_reach),
        unusable: left.unusable.saturating_add(right.unusable),
    }
}

fn stats_over(
    map: &DeviationMap,
    vertices: impl ParallelIterator<Item = usize> + Clone,
    unpaired: usize,
    tolerance_mm: f64,
) -> DeviationStats {
    let values: Vec<f32> = vertices
        .clone()
        .filter_map(|vertex| reading(map, vertex).ok())
        .collect();
    let measured = u32::try_from(values.len()).unwrap_or(u32::MAX);
    let mut unmeasured = vertices
        .filter_map(|vertex| reading(map, vertex).err())
        .reduce(Unmeasured::default, both);
    let unpaired = u32::try_from(unpaired).unwrap_or(u32::MAX);
    unmeasured.unusable = unmeasured.unusable.saturating_add(unpaired);
    if measured < MIN_MEASURED {
        return DeviationStats {
            measured,
            unmeasured,
            summary: None,
        };
    }
    let summary = summarize_measured(&values, tolerance_mm);
    DeviationStats {
        measured,
        unmeasured,
        summary: Some(summary),
    }
}

/// Bits of `value` as an integer that orders like [`f32::total_cmp`].
fn ordered(value: f32) -> u32 {
    let bits = value.to_bits();
    if bits >> 31 == 0 {
        bits | 1 << 31
    } else {
        !bits
    }
}

fn from_ordered(key: u32) -> f32 {
    f32::from_bits(if key >> 31 == 0 {
        !key
    } else {
        key & !(1 << 31)
    })
}

/// Values one task counts; each task has a table of its own to clear and to add up.
const COUNTED: usize = 1 << 18;

/// How many `values` fall on each value of the low sixteen bits of their `key`.
fn histogram(values: &[f32], key: impl Fn(f32) -> Option<u32> + Sync) -> Vec<usize> {
    let empty = || vec![0usize; 1 << 16];
    values
        .par_chunks(COUNTED)
        .map(|values| {
            let mut counts = empty();
            for key in values.iter().filter_map(|&value| key(value)) {
                counts[key as usize & 0xFFFF] += 1;
            }
            counts
        })
        .reduce(empty, |mut left, right| {
            for (total, count) in left.iter_mut().zip(right) {
                *total += count;
            }
            left
        })
}

/// The bin that holds the `rank`-th counted item, from zero, and its rank inside the bin.
fn bin_at(counts: &[usize], mut rank: usize) -> (u32, usize) {
    for (bin, &count) in (0u32..).zip(counts) {
        if rank < count {
            return (bin, rank);
        }
        rank -= count;
    }
    (0, 0)
}

/// The values at `ranks` of the sorted list of `read` values, in `total_cmp` order, without
/// sorting it.
fn at_ranks<const N: usize>(
    values: &[f32],
    read: impl Fn(f32) -> f32 + Sync,
    ranks: [usize; N],
) -> [f64; N] {
    let high = histogram(values, |value| Some(ordered(read(value)) >> 16));
    ranks.map(|rank| {
        let (top, inside) = bin_at(&high, rank);
        let low = histogram(values, |value| {
            let key = ordered(read(value));
            (key >> 16 == top).then_some(key)
        });
        let (bottom, _) = bin_at(&low, inside);
        f64::from(from_ordered(top << 16 | bottom))
    })
}

fn summarize_measured(values: &[f32], tolerance_mm: f64) -> DeviationSummary {
    #[allow(
        clippy::cast_precision_loss,
        reason = "measured count fits f64 exactly"
    )]
    let count = values.len() as f64;
    // The sums keep vertex order: another order would round differently.
    let (mean_abs, mean_square) = rayon::join(
        || {
            let magnitudes = values.iter().map(|&value| f64::from(value).abs());
            magnitudes.sum::<f64>() / count
        },
        || {
            let squares = values
                .iter()
                .map(|&value| f64::from(value) * f64::from(value));
            squares.sum::<f64>() / count
        },
    );
    let inside = values
        .par_iter()
        .filter(|&&value| f64::from(value).abs() <= tolerance_mm)
        .count();

    let middle = values.len() / 2;
    let median = if values.len().is_multiple_of(2) {
        let [below, above] = at_ranks(values, identity, [middle - 1, middle]);
        below.midpoint(above)
    } else {
        at_ranks(values, identity, [middle])[0]
    };
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "count is at most the measured vertex count and the rank is positive"
    )]
    let p95_index = (count * 0.95).ceil() as usize;
    let [p95, max_abs] = at_ranks(
        values,
        f32::abs,
        [p95_index.clamp(1, values.len()) - 1, values.len() - 1],
    );

    DeviationSummary {
        #[allow(
            clippy::cast_precision_loss,
            reason = "measured count fits f64 exactly"
        )]
        within_tolerance: inside as f64 / count,
        mean_abs,
        rms: mean_square.sqrt(),
        median,
        p95,
        max_abs,
    }
}
