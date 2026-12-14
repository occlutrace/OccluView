//! One pointer step: endpoint raycast, pointer-path sampling, dab, journal slice.
//!
//! `SculptSession::dab_at_ray` and its visibility and cancellation variants are
//! the public entry points; all three run `dab_at_ray_visible_with_cancel`. The
//! sweep state carries from one call to the next, and a discontinuity starts a
//! new segment instead of sweeping across the gap. A completed call publishes one
//! `TopoSlice`, empty when the step committed no topology. A stop observed by the
//! cancellable core returns `Err`, possibly after an edit, and leaves the session
//! unusable.

use std::sync::atomic::AtomicBool;

use crate::sculpt_session::{diag, visible_ray};

use super::*;

/// Knife dab spacing as a share of the brush radius.
const KNIFE_SPACING_SHARE: f64 = 0.10;
/// Ball and cylinder dab spacing as a share of the brush radius.
const BALL_SPACING_SHARE: f64 = 0.15;
/// Floor for dab spacing and path sampling, in millimeters.
const MIN_SPACING_MM: f64 = 0.03;

/// Distance between dabs along the travel path in millimeters: a tip-dependent
/// share of `|radius_mm|`, floored at `MIN_SPACING_MM`, so the sign of the
/// radius is ignored.
#[must_use]
pub fn tip_dab_spacing_mm(tip: TipStamp, radius_mm: f64) -> f64 {
    let share = match tip {
        TipStamp::Knife => KNIFE_SPACING_SHARE,
        TipStamp::Ball | TipStamp::Cylinder => BALL_SPACING_SHARE,
    };
    (radius_mm.abs() * share).max(MIN_SPACING_MM)
}

/// Path sample spacing as a share of the brush radius, floored at `MIN_SPACING_MM`.
const PATH_SAMPLE_SHARE: f64 = 0.5;
/// One step's reach cap in millimeters.
const STEP_TRAVEL_MM: f64 = 3.0;
/// Floor of the step reach as a share of the brush radius.
const MIN_STEP_TRAVEL_SHARE: f64 = 2.0;
/// Cap of the step reach as a share of the brush radius.
const MAX_STEP_TRAVEL_SHARE: f64 = 4.0;
/// Attempts to find the start of the last sweepable tail of a long jump.
const STRETCH_START_TRIES: usize = 3;
/// Bisection levels per sample interval before the path counts as broken.
const PATH_REFINE_DEPTH: u32 = 3;

enum PathTrace {
    Continuous,
    /// A sample missed the surface or crossed a gap; the prefix stands.
    Broken,
    /// No sampled tail lies within the step reach, or the travel is not finite;
    /// the step restarts at the endpoint as a press.
    TooFar,
}

impl SculptSession {
    /// One step's sweep reach in millimeters: capped at `STEP_TRAVEL_MM` and at
    /// `MAX_STEP_TRAVEL_SHARE` radii, then floored at `MIN_STEP_TRAVEL_SHARE` radii.
    pub(super) fn step_reach_mm(radius: f64) -> f64 {
        STEP_TRAVEL_MM
            .min(radius * MAX_STEP_TRAVEL_SHARE)
            .max(radius * MIN_STEP_TRAVEL_SHARE)
    }

    /// Whether the next hit stays in the continuity window: a finite distance
    /// at most `max(0.6, 0.8 * |radius|, 8 * |spacing|)` and normal cosine at
    /// least -0.35; a degenerate normal on either side counts as continuous.
    fn hits_are_continuous(
        previous: (DVec3, DVec3),
        hit: DVec3,
        normal: DVec3,
        radius: f64,
        spacing: f64,
    ) -> bool {
        let distance = (hit - previous.0).length();
        if !distance.is_finite()
            || distance > 0.6f64.max(radius.abs() * 0.8).max(spacing.abs() * 8.0)
        {
            return false;
        }
        let previous_normal = previous.1.normalize_or_zero();
        let next_normal = normal.normalize_or_zero();
        previous_normal.length() <= 1e-9
            || next_normal.length() <= 1e-9
            || previous_normal.dot(next_normal) >= -0.35
    }

    fn interpolated_ray(
        start: StrokePathState,
        origin: DVec3,
        dir: DVec3,
        amount: f64,
    ) -> (DVec3, DVec3) {
        let t = amount.clamp(0.0, 1.0);
        let ray_origin = start.origin + ((origin - start.origin) * t);
        let mixed = start.dir + ((dir - start.dir) * t);
        let ray_dir = if mixed.length() > 1e-12 {
            mixed.normalize_or_zero()
        } else {
            start.dir
        };
        (ray_origin, ray_dir)
    }

    /// Apply one ray step with unbounded visibility: raycast the endpoint, trace
    /// the swept segment from the previous hit, then deform and remesh on a hit.
    /// Every call returns one journal slice, empty on a miss. `radius` is the
    /// falloff radius in millimeters, `strength` runs from 0 to 1, and `hold` skips
    /// the sweep and dabs once at the endpoint.
    #[expect(
        clippy::too_many_arguments,
        reason = "the public step entry point keeps the brush fields in one call"
    )]
    pub fn dab_at_ray(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        radius: f64,
        strength: f64,
        mode: BrushMode,
        hold: bool,
    ) -> StrokePathResult {
        self.dab_at_ray_visible(
            origin,
            dir,
            radius,
            strength,
            mode,
            hold,
            SculptRayConstraints::default(),
        )
    }

    /// One call is one step and returns at most one journal slice. The sweep path
    /// carries across calls; different `clip_planes` contents drop it, as does a
    /// near or far change while the previous or new far bound is infinite. A
    /// non-positive or non-finite `radius` or `strength` leaves the surface
    /// unchanged.
    #[expect(
        clippy::too_many_arguments,
        reason = "the public step entry point keeps the brush fields in one call"
    )]
    pub fn dab_at_ray_visible(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        radius: f64,
        strength: f64,
        mode: BrushMode,
        hold: bool,
        constraints: SculptRayConstraints<'_>,
    ) -> StrokePathResult {
        match self.dab_at_ray_visible_with_cancel(
            origin,
            dir,
            radius,
            strength,
            mode,
            hold,
            constraints,
            &NoCancellation,
        ) {
            Ok(result) => result,
            Err(never) => match never {},
        }
    }

    /// Cancellable form; `None` means a stop was observed and the session must be
    /// discarded. `Some` with `hit == None` covers a miss, a bad triangle or a break.
    /// Visibility constraints apply as in [`Self::dab_at_ray_visible`].
    #[expect(
        clippy::too_many_arguments,
        reason = "the public cancellable entry point keeps the brush fields in one call"
    )]
    pub fn dab_at_ray_visible_cancellable(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        radius: f64,
        strength: f64,
        mode: BrushMode,
        hold: bool,
        constraints: SculptRayConstraints<'_>,
        cancel: &AtomicBool,
    ) -> Option<StrokePathResult> {
        self.dab_at_ray_visible_with_cancel(
            origin,
            dir,
            radius,
            strength,
            mode,
            hold,
            constraints,
            cancel,
        )
        .ok()
    }

    /// Core of the public step entry points; `Err` is the stop reported by
    /// `cancel`. A stop after the dab can leave the mesh edited without a
    /// published journal slice, so the session must be discarded.
    #[expect(
        clippy::too_many_arguments,
        reason = "the cancellable core keeps the brush fields in one call"
    )]
    pub(super) fn dab_at_ray_visible_with_cancel<C: Cancellation>(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        radius: f64,
        strength: f64,
        mode: BrushMode,
        hold: bool,
        constraints: SculptRayConstraints<'_>,
        cancel: &C,
    ) -> Result<StrokePathResult, C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        if self.stroke_clip_planes != constraints.clip_planes {
            self.stroke_path = None;
            self.stroke_clip_planes.clear();
            self.stroke_clip_planes
                .extend_from_slice(constraints.clip_planes);
        }
        let dir = dir.normalize_or_zero();
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        // Everything this call commits publishes as one journal slice.
        let (slice_mark, slice_base) = self.topo_slice_point();
        let diag_before = diag::peek();
        self.live_kin = LiveKinematics::default();
        let spacing = tip_dab_spacing_mm(self.brush_tip, radius);
        let (mut moved, hit, applied) = self.stroke_step(
            origin,
            dir,
            radius,
            strength,
            mode,
            hold,
            spacing,
            constraints,
            cancel,
        )?;
        ensure_not_cancelled(cancel, CancelCheckpoint::AfterDab)?;
        moved.sort_unstable();
        moved.dedup();
        let live = self.capture_live_trace(
            diag_before,
            u32::from(applied),
            &moved,
            true,
            hit.is_some(),
            self.topo_journal
                .added_verts
                .len()
                .saturating_sub(slice_mark.added_verts) as u32,
            self.topo_journal
                .added_tris
                .len()
                .saturating_sub(slice_mark.added_tris) as u32,
            self.topo_journal
                .rewired
                .len()
                .saturating_sub(slice_mark.rewired) as u32,
            self.topo_journal
                .collapsed
                .len()
                .saturating_sub(slice_mark.collapsed) as u32,
        );
        ensure_not_cancelled(cancel, CancelCheckpoint::Finish)?;
        Ok(StrokePathResult {
            hit,
            moved,
            complete: true,
            topo: self.publish_topology_slice(&slice_mark, &slice_base),
            live,
        })
    }

    /// Break ray-path continuity without closing the stroke or its undo record.
    /// The next ray starts a fresh dab instead of sweeping across the gap.
    pub fn break_stroke_path(&mut self) {
        self.stroke_path = None;
        self.dab_path.clear();
        self.dab_path_spacing = 0.0;
        self.dab_axis = None;
    }

    /// Raycast, sweep, deform and remesh; returns dirty vertices, endpoint hit and
    /// whether a dab ran.
    #[expect(
        clippy::too_many_arguments,
        reason = "the step keeps the brush fields, path scale and constraints in one call"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "the endpoint raycast, sweep, dab and path update share one `&mut self` borrow"
    )]
    fn stroke_step<C: Cancellation>(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        radius: f64,
        strength: f64,
        mode: BrushMode,
        hold: bool,
        spacing: f64,
        constraints: SculptRayConstraints<'_>,
        cancel: &C,
    ) -> Result<(Vec<u32>, Option<(DVec3, DVec3)>, bool), C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        let endpoint_hit =
            self.raycast_visible_for_brush_with_cancel(origin, dir, constraints, cancel)?;
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        let Some((endpoint, endpoint_normal)) = endpoint_hit else {
            // A miss means the pointer left the surface: drop the sweep.
            self.stroke_path = None;
            self.dab_axis = None;
            return Ok((Vec::new(), None, false));
        };
        let Some(endpoint_triangle) = self.hit_triangle else {
            self.stroke_path = None;
            return Ok((Vec::new(), None, false));
        };
        if let Some(previous) = self.stroke_path {
            let both_finite = previous.far.is_finite() && constraints.far.is_finite();
            if !both_finite
                && (previous.near != constraints.near || previous.far != constraints.far)
            {
                self.stroke_path = None;
            }
        }
        let previous = if hold { None } else { self.stroke_path };
        let view_axis = self.stroke_path.map_or(dir, |state| state.view_axis);
        self.dab_path.clear();
        let traced = match previous {
            None => PathTrace::Continuous,
            Some(previous) => self.trace_path(
                previous,
                (origin, dir, constraints),
                (endpoint, endpoint_normal, endpoint_triangle),
                radius,
                spacing,
                cancel,
            )?,
        };
        let (previous, continuous) = match traced {
            PathTrace::Continuous => (previous, true),
            PathTrace::Broken => (previous, false),
            // No reachable tail: apply this step as a press at the endpoint.
            PathTrace::TooFar => {
                self.dab_path.clear();
                (None, true)
            }
        };
        let swept = self.dab_path.len() >= 2 && self.path_length() > 1e-9;
        if previous.is_some() && !swept {
            ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
            self.dab_path.clear();
            if !continuous {
                self.stroke_path = None;
                self.dab_axis = None;
                return Ok((Vec::new(), None, false));
            }
            // Pointer did not move along the surface; a still hand doses via hold.
            self.stroke_path = Some(StrokePathState {
                origin,
                dir,
                view_axis,
                hit: endpoint,
                normal: endpoint_normal,
                triangle: endpoint_triangle,
                near: constraints.near,
                far: constraints.far,
            });
            return Ok((Vec::new(), Some((endpoint, endpoint_normal)), false));
        }
        let (center, triangle) = match self.dab_path.last() {
            Some(sample) if swept => (sample.point, sample.triangle),
            _ => (endpoint, endpoint_triangle),
        };
        self.hit_triangle = Some(triangle);
        if swept {
            self.dab_path_spacing = spacing;
            // The knife reads each segment's bearing; the memory keeps the
            // travel on the view plane.
            let travel = center - self.dab_path[0].point;
            let on_plane = travel - (view_axis * travel.dot(view_axis));
            if on_plane.length() > 1e-9 {
                self.dab_axis_memory = Some(on_plane.normalize_or_zero());
            }
            self.dab_axis = self.dab_axis_memory;
        } else {
            let along_view = dir - (endpoint_normal * dir.dot(endpoint_normal));
            self.dab_axis = self.dab_axis_memory.or_else(|| {
                (along_view.length() > 1e-9).then(|| along_view * (1.0 / along_view.length()))
            });
        }
        ensure_not_cancelled(cancel, CancelCheckpoint::BeforeDab)?;
        let moved = self.dab(&Dab {
            center,
            radius,
            strength,
            view: dir,
            mode,
        });
        ensure_not_cancelled(cancel, CancelCheckpoint::AfterDab)?;
        self.dab_path.clear();
        if !continuous {
            // The swept prefix is applied; the break starts a new segment next call.
            self.stroke_path = None;
            self.dab_axis = None;
            return Ok((moved, None, true));
        }
        let current_hit =
            self.raycast_visible_for_brush_with_cancel(origin, dir, constraints, cancel)?;
        ensure_not_cancelled(cancel, CancelCheckpoint::Finish)?;
        self.stroke_path = match (current_hit, self.hit_triangle) {
            (Some((hit, normal)), Some(triangle)) => Some(StrokePathState {
                origin,
                dir,
                view_axis,
                hit,
                normal,
                triangle,
                near: constraints.near,
                far: constraints.far,
            }),
            _ => None,
        };
        Ok((
            moved,
            Some(current_hit.unwrap_or((endpoint, endpoint_normal))),
            true,
        ))
    }

    /// Sample the pointer path into `dab_path` with interpolated rays; a long jump
    /// starts at a recent tail.
    #[expect(
        clippy::too_many_arguments,
        reason = "the sample walk keeps the ray, scale and endpoint in one call"
    )]
    fn trace_path<C: Cancellation>(
        &mut self,
        previous: StrokePathState,
        ray: (DVec3, DVec3, SculptRayConstraints<'_>),
        end: (DVec3, DVec3, u32),
        radius: f64,
        spacing: f64,
        cancel: &C,
    ) -> Result<PathTrace, C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        let (endpoint, endpoint_normal, endpoint_triangle) = end;
        let sample_step = (radius * PATH_SAMPLE_SHARE).max(MIN_SPACING_MM);
        let reach = Self::step_reach_mm(radius).max(sample_step);
        let travel = (endpoint - previous.hit).length();
        if !travel.is_finite() {
            return Ok(PathTrace::TooFar);
        }
        let mut last = (0.0, previous.hit, previous.normal);
        let mut start_triangle = previous.triangle;
        let mut stretch = travel;
        if travel > reach {
            let mut amount = 1.0 - reach / travel;
            let mut start = None;
            for _ in 0..STRETCH_START_TRIES {
                ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
                let Some((hit, normal, triangle)) =
                    self.path_ray_hit(previous, ray, amount, cancel)?
                else {
                    break;
                };
                let span = (endpoint - hit).length();
                if span <= reach {
                    start = Some(((amount, hit, normal), triangle, span));
                    break;
                }
                amount = 1.0 - (1.0 - amount) * reach / span;
            }
            let Some((from, triangle, span)) = start else {
                return Ok(PathTrace::TooFar);
            };
            last = from;
            start_triangle = triangle;
            stretch = span;
        }
        self.dab_path.push(PathSample {
            point: last.1,
            triangle: start_triangle,
        });
        let first = last.0;
        let count = ((stretch / sample_step).ceil() as usize).max(1);
        for index in 1..=count {
            ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
            let amount = first + (1.0 - first) * index as f64 / count as f64;
            let next = if index == count {
                (amount, endpoint, endpoint_normal, endpoint_triangle)
            } else {
                let Some((hit, normal, triangle)) =
                    self.path_ray_hit(previous, ray, amount, cancel)?
                else {
                    return Ok(PathTrace::Broken);
                };
                (amount, hit, normal, triangle)
            };
            if !self.join_path(
                previous,
                ray,
                last,
                next,
                (radius, spacing),
                PATH_REFINE_DEPTH,
                cancel,
            )? {
                return Ok(PathTrace::Broken);
            }
            last = (next.0, next.1, next.2);
        }
        ensure_not_cancelled(cancel, CancelCheckpoint::Finish)?;
        Ok(PathTrace::Continuous)
    }

    /// The surface under an interpolated ray and the face it hit.
    fn path_ray_hit<C: Cancellation>(
        &mut self,
        previous: StrokePathState,
        ray: (DVec3, DVec3, SculptRayConstraints<'_>),
        amount: f64,
        cancel: &C,
    ) -> Result<Option<(DVec3, DVec3, u32)>, C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::PathRaycast)?;
        let (origin, dir, constraints) = ray;
        let (mut ray_origin, mut ray_dir) = Self::interpolated_ray(previous, origin, dir, amount);
        let mut interpolated_constraints = constraints;
        if previous.far.is_finite() && constraints.far.is_finite() {
            let narrowed = visible_ray::interpolate_visible_segment(
                (previous.origin, previous.dir, previous.near, previous.far),
                (origin, dir, constraints.near, constraints.far),
                amount,
            );
            ray_origin = narrowed.0;
            ray_dir = narrowed.1;
            interpolated_constraints.near = 0.0;
            interpolated_constraints.far = narrowed.2;
        }
        let Some((hit, normal)) = self.raycast_visible_for_brush_with_cancel(
            ray_origin,
            ray_dir,
            interpolated_constraints,
            cancel,
        )? else {
            return Ok(None);
        };
        ensure_not_cancelled(cancel, CancelCheckpoint::PathRaycast)?;
        let Some(triangle) = self.hit_triangle else {
            return Ok(None);
        };
        Ok(Some((hit, normal, triangle)))
    }

    /// Append `to` after `from`, bisecting the ray interval while the hits are
    /// too far apart. Returns false when a gap stays open; samples appended for
    /// the reachable prefix are kept.
    #[expect(
        clippy::too_many_arguments,
        reason = "recursion carries the same ray and scale context"
    )]
    fn join_path<C: Cancellation>(
        &mut self,
        previous: StrokePathState,
        ray: (DVec3, DVec3, SculptRayConstraints<'_>),
        from: (f64, DVec3, DVec3),
        to: (f64, DVec3, DVec3, u32),
        scale: (f64, f64),
        depth: u32,
        cancel: &C,
    ) -> Result<bool, C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        let (radius, spacing) = scale;
        if Self::hits_are_continuous((from.1, from.2), to.1, to.2, radius, spacing) {
            self.dab_path.push(PathSample {
                point: to.1,
                triangle: to.3,
            });
            return Ok(true);
        }
        if depth == 0 {
            return Ok(false);
        }
        let amount = f64::midpoint(from.0, to.0);
        let Some((hit, normal, triangle)) = self.path_ray_hit(previous, ray, amount, cancel)? else {
            return Ok(false);
        };
        if !self.join_path(
            previous,
            ray,
            from,
            (amount, hit, normal, triangle),
            scale,
            depth - 1,
            cancel,
        )? {
            return Ok(false);
        }
        self.join_path(
            previous,
            ray,
            (amount, hit, normal),
            to,
            scale,
            depth - 1,
            cancel,
        )
    }
}
