//! Tip stamp weights integrated along a stroke travel segment.

use glam::DVec3;

use crate::{CYLINDER_PLATEAU, KNIFE_CROSS_RADIUS_SHARE, TipStamp, ball_weight, cylinder_weight};

/// Five-point Gauss-Legendre nodes on [-1, 1].
const GAUSS_NODES: [f64; 5] = [
    -0.906_179_845_938_664,
    -0.538_469_310_105_683,
    0.0,
    0.538_469_310_105_683,
    0.906_179_845_938_664,
];

const GAUSS_WEIGHTS: [f64; 5] = [
    0.236_926_885_056_189,
    0.478_628_670_499_366,
    0.568_888_888_888_889,
    0.478_628_670_499_366,
    0.236_926_885_056_189,
];

/// Tip share integrated along the travel segment, in millimeters; `offset` runs
/// from the segment start and `segment` sets the knife bearing.
pub fn segment_stamp_weight(tip: TipStamp, offset: DVec3, segment: DVec3, radius_mm: f64) -> f64 {
    let length = segment.length();
    if !(length > 1e-12) || !(radius_mm > 0.0) || !offset.is_finite() || !length.is_finite() {
        return 0.0;
    }
    let axis = segment * (1.0 / length);
    let along = offset.dot(axis);
    let across = (offset - axis * along).length();
    let cross = match tip {
        TipStamp::Knife => across / KNIFE_CROSS_RADIUS_SHARE,
        TipStamp::Ball | TipStamp::Cylinder => across,
    };
    if !(cross < radius_mm) {
        return 0.0;
    }
    let half = (radius_mm * radius_mm - cross * cross).sqrt();
    let (lo, hi) = ((along - half).max(0.0), (along + half).min(length));
    if !(hi > lo) {
        return 0.0;
    }
    let profile = |t: f64| {
        let distance = (t - along).hypot(cross);
        match tip {
            TipStamp::Ball | TipStamp::Knife => ball_weight(distance, radius_mm),
            TipStamp::Cylinder => cylinder_weight(distance, radius_mm),
        }
    };
    let mut cuts = [0.0; 6];
    let mut count = 1;
    cuts[0] = lo;
    let mut add_cut = |edge: f64| {
        if edge > lo && edge < hi && count < cuts.len() - 1 {
            cuts[count] = edge;
            count += 1;
        }
    };
    // The falloffs peak at `along`; split there so Gauss-Legendre never integrates across
    // the kink on the travel axis.
    add_cut(along);
    if tip == TipStamp::Cylinder {
        let plateau = radius_mm * CYLINDER_PLATEAU;
        if cross < plateau {
            let inner = (plateau * plateau - cross * cross).sqrt();
            for edge in [along - inner, along + inner] {
                add_cut(edge);
            }
        }
    }
    cuts[..count].sort_unstable_by(f64::total_cmp);
    cuts[count] = hi;
    count += 1;
    let mut total = 0.0;
    for piece in cuts[..count].windows(2) {
        let (a, b) = (piece[0], piece[1]);
        let (middle, half_width) = (f64::midpoint(a, b), (b - a) * 0.5);
        for (node, weight) in GAUSS_NODES.iter().zip(GAUSS_WEIGHTS) {
            total += weight * profile(middle + half_width * node) * half_width;
        }
    }
    total
}

#[cfg(test)]
mod tests;
