//! Dabs along the pointer path, spaced by the brush size and by the time of the input, so that
//! the same pointer motion gives the same shape however many frames or dabs it was cut into.
#![allow(
    clippy::cast_possible_truncation,
    reason = "Fractions of a path narrow to the f32 of a ray."
)]

use glam::Vec3;

use occluview_sculpt::DWELL_FULL_DOSE_MS;

use crate::sculpt::kernel::BrushRayStep;

use super::same_brush_and_clip;

/// Pointer travel between two dabs, in brush radii.
const SPACING_RADII: f32 = 0.5;
/// Input time between two dabs of a slow or resting brush, per millimeter of brush radius, and
/// the bounds of that time. A large brush takes longer to compute one dab, so it takes fewer,
/// but no dab stands for more time than the full dose.
const DWELL_MS_PER_RADIUS_MM: f64 = 44.0;
const DWELL_MIN_MS: f64 = 33.0;
const DWELL_MAX_MS: f64 = DWELL_FULL_DOSE_MS;
/// Input silence after which a sample starts over instead of joining the previous one.
const GAP_MS: f64 = 250.0;
/// The most dabs one pair of samples is cut into; a longer jump widens the spacing.
const MAX_DABS_PER_SAMPLE: f32 = 256.0;

/// One dab to apply and the input time it stands for, which sets its dose.
pub(in crate::sculpt) struct Dab {
    pub(in crate::sculpt) step: BrushRayStep,
    pub(in crate::sculpt) elapsed_ms: f64,
}

/// The pointer path of the running stroke and how much of it no dab covers yet.
#[derive(Default)]
pub(in crate::sculpt) struct StrokeResampler {
    /// The latest sample of the path; `None` before the first and after a break.
    last: Option<BrushRayStep>,
    /// Travel and time from the last dab to `last`.
    travel_mm: f32,
    waited_ms: f64,
    /// Input time of the last dab; kept across strokes, as a dose is.
    dabbed_at_ms: Option<f64>,
}

impl StrokeResampler {
    /// Start a stroke: its first sample is a dab of its own.
    pub(in crate::sculpt) fn begin(&mut self) {
        self.last = None;
        self.travel_mm = 0.0;
        self.waited_ms = 0.0;
    }

    /// Take the next sample of the path and append the dabs it completes.
    pub(in crate::sculpt) fn push(&mut self, step: &BrushRayStep, dabs: &mut Vec<Dab>) {
        // A held pointer joins the path too: dabbing every held report would queue more work
        // than a large brush on a dense scan can compute, without end.
        let joins = self
            .last
            .as_ref()
            .filter(|last| same_brush_and_clip(last, step) && step.at_ms - last.at_ms <= GAP_MS);
        let Some(last) = joins.cloned() else {
            // A changed brush or a pause: what led here is closed first.
            self.flush(dabs);
            self.dab_sample(step, dabs);
            return;
        };
        let spacing = (step.radius_mm * SPACING_RADII).max(f32::EPSILON);
        let dwell =
            (f64::from(step.radius_mm) * DWELL_MS_PER_RADIUS_MM).clamp(DWELL_MIN_MS, DWELL_MAX_MS);
        let length = across(&last, step);
        let spacing = spacing.max(length / MAX_DABS_PER_SAMPLE);
        let duration = (step.at_ms - last.at_ms).max(0.0);
        // Fraction of the segment up to the latest dab.
        let mut done = 0.0_f64;
        loop {
            let by_travel = if length > 0.0 {
                f64::from((spacing - self.travel_mm).max(0.0) / length)
            } else {
                f64::INFINITY
            };
            let by_time = if duration > 0.0 {
                (dwell - self.waited_ms).max(0.0) / duration
            } else {
                f64::INFINITY
            };
            let ahead = by_travel.min(by_time);
            if done + ahead > 1.0 + 1e-6 {
                break;
            }
            done = (done + ahead).min(1.0);
            let dab = between(&last, step, done);
            let elapsed_ms = self.waited_ms + ahead * duration;
            self.dabbed_at_ms = Some(dab.at_ms);
            self.travel_mm = 0.0;
            self.waited_ms = 0.0;
            dabs.push(Dab {
                step: dab,
                elapsed_ms: elapsed_ms.min(DWELL_FULL_DOSE_MS),
            });
        }
        self.travel_mm += (1.0 - done) as f32 * length;
        self.waited_ms += (1.0 - done) * duration;
        self.last = Some(step.clone());
    }

    /// Dab the end of the path that no dab has reached, and forget the path.
    pub(in crate::sculpt) fn flush(&mut self, dabs: &mut Vec<Dab>) {
        let Some(last) = self.last.take() else {
            return;
        };
        // Rounding leaves a hair of travel behind a dab that landed on the sample.
        if self.travel_mm > last.radius_mm * 0.01 || self.waited_ms > 1.0 {
            self.dabbed_at_ms = Some(last.at_ms);
            dabs.push(Dab {
                elapsed_ms: self.waited_ms.min(DWELL_FULL_DOSE_MS),
                step: last,
            });
        }
        self.travel_mm = 0.0;
        self.waited_ms = 0.0;
    }

    /// Dab `step` itself, dosed by the input time since the previous dab.
    fn dab_sample(&mut self, step: &BrushRayStep, dabs: &mut Vec<Dab>) {
        let elapsed_ms = self
            .dabbed_at_ms
            .map_or(DWELL_FULL_DOSE_MS, |at| (step.at_ms - at).max(0.0));
        self.dabbed_at_ms = Some(step.at_ms);
        self.last = Some(step.clone());
        self.travel_mm = 0.0;
        self.waited_ms = 0.0;
        dabs.push(Dab {
            step: step.clone(),
            elapsed_ms: elapsed_ms.min(DWELL_FULL_DOSE_MS),
        });
    }
}

/// Distance between two view rays across the view direction.
fn across(from: &BrushRayStep, to: &BrushRayStep) -> f32 {
    let direction = Vec3::from_array(to.direction).normalize_or_zero();
    let offset = Vec3::from_array(to.origin) - Vec3::from_array(from.origin);
    offset.reject_from_normalized(direction).length()
}

/// The sample `amount` of the way from `from` to `to`, under the brush of `to`.
fn between(from: &BrushRayStep, to: &BrushRayStep, amount: f64) -> BrushRayStep {
    let fraction = amount.clamp(0.0, 1.0) as f32;
    let lerp = |a: f32, b: f32| a + (b - a) * fraction;
    let origin = Vec3::from_array(from.origin).lerp(Vec3::from_array(to.origin), fraction);
    let direction = Vec3::from_array(from.direction)
        .lerp(Vec3::from_array(to.direction), fraction)
        .try_normalize()
        .map_or(to.direction, |direction| direction.to_array());
    BrushRayStep {
        origin: origin.to_array(),
        direction,
        near_mm: lerp(from.near_mm, to.near_mm),
        far_mm: lerp(from.far_mm, to.far_mm),
        at_ms: from.at_ms + (to.at_ms - from.at_ms) * amount,
        ..to.clone()
    }
}

#[cfg(test)]
mod tests;
