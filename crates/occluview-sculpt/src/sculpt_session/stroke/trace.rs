//! One pointer step: endpoint raycast, pointer-path sampling, dab, journal slice.
//! Sweep state carries between calls; a cancelled call may have edited the mesh,
//! so discard the session.

use std::sync::atomic::AtomicBool;

use glam::DVec3;

use crate::sculpt_session::visible_ray;
use crate::sculpt_session::{
    BrushMode, Dab, PathSample, SculptRayConstraints, SculptSession, StrokePathResult,
    StrokePathState, TipStamp,
};

use super::{CancelCheckpoint, Cancellation, NoCancellation, ensure_not_cancelled};

const KNIFE_SPACING_SHARE: f64 = 0.10;

const BALL_SPACING_SHARE: f64 = 0.15;

const MIN_SPACING_MM: f64 = 0.03;

/// Pointer ray and brush fields for one stroke step.
#[derive(Clone, Copy, Debug)]
pub struct BrushStep {
    /// Ray origin in mesh-local millimeters.
    pub origin: DVec3,
    /// Ray direction in mesh-local space.
    pub dir: DVec3,
    /// Falloff radius in mesh-local millimeters.
    pub radius: f64,
    /// Requested intensity from 0 to 1.
    pub strength: f64,
    /// Deformation to apply.
    pub mode: BrushMode,
    /// Dwell at the endpoint without sweeping.
    pub hold: bool,
}

/// Distance between dabs along the travel path in mm; the radius sign is ignored.
#[must_use]
pub fn tip_dab_spacing_mm(tip: TipStamp, radius_mm: f64) -> f64 {
    let share = match tip {
        TipStamp::Knife => KNIFE_SPACING_SHARE,
        TipStamp::Ball | TipStamp::Cylinder => BALL_SPACING_SHARE,
    };
    (radius_mm.abs() * share).max(MIN_SPACING_MM)
}

const PATH_SAMPLE_SHARE: f64 = 0.5;

const STEP_TRAVEL_MM: f64 = 3.0;

const MIN_STEP_TRAVEL_SHARE: f64 = 2.0;

const MAX_STEP_TRAVEL_SHARE: f64 = 4.0;

const STRETCH_START_TRIES: usize = 3;

const PATH_REFINE_DEPTH: u32 = 3;

enum PathTrace {
    Continuous,
    Broken,
    TooFar,
}

#[derive(Clone, Copy)]
struct StepContext<'a> {
    step: BrushStep,
    constraints: SculptRayConstraints<'a>,
    spacing: f64,
}

#[derive(Clone, Copy)]
struct StepEndpoint {
    point: DVec3,
    normal: DVec3,
    triangle: u32,
}

#[derive(Clone, Copy)]
struct StepTarget {
    center: DVec3,
    endpoint_normal: DVec3,
}

#[derive(Clone, Copy)]
struct PathRay<'a> {
    origin: DVec3,
    dir: DVec3,
    constraints: SculptRayConstraints<'a>,
}

#[derive(Clone, Copy)]
struct PathScale {
    radius: f64,
    spacing: f64,
}

#[derive(Clone, Copy)]
struct PathTraceContext<'a> {
    previous: StrokePathState,
    ray: PathRay<'a>,
    scale: PathScale,
}

#[derive(Clone, Copy)]
struct PathPoint {
    amount: f64,
    hit: DVec3,
    normal: DVec3,
}

#[derive(Clone, Copy)]
struct PathHit {
    amount: f64,
    hit: DVec3,
    normal: DVec3,
    triangle: u32,
}

#[derive(Clone, Copy)]
struct PathSampling {
    last: PathPoint,
    start_triangle: u32,
    stretch: f64,
    sample_step: f64,
}

#[derive(Clone, Copy)]
struct PathJoin {
    from: PathPoint,
    to: PathHit,
    depth: u32,
}

impl SculptSession {
    pub(super) fn step_reach_mm(radius: f64) -> f64 {
        STEP_TRAVEL_MM
            .min(radius * MAX_STEP_TRAVEL_SHARE)
            .max(radius * MIN_STEP_TRAVEL_SHARE)
    }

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

    /// Apply one ray step with unbounded visibility. `radius` is in mm, `strength`
    /// runs 0 to 1, and `hold` dabs once at the endpoint without sweeping.
    pub fn dab_at_ray(&mut self, step: BrushStep) -> StrokePathResult {
        self.dab_at_ray_visible(step, SculptRayConstraints::default())
    }

    /// One call is one step and returns at most one journal slice. A non-positive or
    /// non-finite `radius` or `strength` leaves the surface unchanged.
    pub fn dab_at_ray_visible(
        &mut self,
        step: BrushStep,
        constraints: SculptRayConstraints<'_>,
    ) -> StrokePathResult {
        match self.dab_at_ray_visible_with_cancel(step, constraints, &NoCancellation) {
            Ok(result) => result,
            Err(never) => match never {},
        }
    }

    /// Cancellable form; `None` means a stop was observed and the session must be discarded.
    pub fn dab_at_ray_visible_cancellable(
        &mut self,
        step: BrushStep,
        constraints: SculptRayConstraints<'_>,
        cancel: &AtomicBool,
    ) -> Option<StrokePathResult> {
        self.dab_at_ray_visible_with_cancel(step, constraints, cancel)
            .ok()
    }

    /// Core of the public step entry points; `Err` is the stop reported by `cancel`. A stop
    /// after the dab can leave the mesh edited without a published journal slice.
    pub(super) fn dab_at_ray_visible_with_cancel<C: Cancellation>(
        &mut self,
        step: BrushStep,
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
        let dir = step.dir.normalize_or_zero();
        let step = BrushStep { dir, ..step };
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        // Everything this call commits publishes as one journal slice.
        let (slice_mark, slice_base) = self.topo_slice_point();
        let spacing = tip_dab_spacing_mm(self.brush_tip.stamp(), step.radius);
        let (mut moved, hit, applied) = self.stroke_step(step, spacing, constraints, cancel)?;
        ensure_not_cancelled(cancel, CancelCheckpoint::AfterDab)?;
        // Arguments that may not move the surface applied nothing, whatever the sweep did.
        let applied = applied
            && step.radius.is_finite()
            && step.radius > 0.0
            && step.strength.is_finite()
            && step.strength > 0.0;
        moved.sort_unstable();
        moved.dedup();
        ensure_not_cancelled(cancel, CancelCheckpoint::Finish)?;
        Ok(StrokePathResult {
            hit,
            moved,
            complete: true,
            applied,
            topo: self.publish_topology_slice(&slice_mark, &slice_base),
        })
    }

    /// Break ray-path continuity without closing the stroke or its undo record.
    pub fn break_stroke_path(&mut self) {
        self.stroke_path = None;
        self.dab_path.clear();
        self.dab_path_spacing = 0.0;
        self.dab_axis = None;
    }

    /// Raycast, sweep, deform and remesh; returns dirty vertices, endpoint hit and
    /// whether a dab ran.
    fn stroke_step<C: Cancellation>(
        &mut self,
        step: BrushStep,
        spacing: f64,
        constraints: SculptRayConstraints<'_>,
        cancel: &C,
    ) -> Result<(Vec<u32>, Option<(DVec3, DVec3)>, bool), C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        let context = StepContext {
            step,
            constraints,
            spacing,
        };
        let Some(endpoint) = self.step_endpoint(&context, cancel)? else {
            return Ok((Vec::new(), None, false));
        };
        // With an infinite far on either side, a changed interval drops the carried path.
        self.reset_path_for_interval(constraints);
        let previous = if step.hold { None } else { self.stroke_path };
        let view_axis = self.stroke_path.map_or(step.dir, |state| state.view_axis);
        self.dab_path.clear();
        let traced = match previous {
            None => PathTrace::Continuous,
            Some(previous) => self.trace_step_path(previous, &context, endpoint, cancel)?,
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
            return self.stationary_step_result(&context, endpoint, continuous, cancel);
        }
        let (center, triangle) = match self.dab_path.last() {
            Some(sample) if swept => (sample.point, sample.triangle),
            _ => (endpoint.point, endpoint.triangle),
        };
        self.hit_triangle = Some(triangle);
        self.apply_step_dab_axis(
            &context,
            view_axis,
            swept,
            StepTarget {
                center,
                endpoint_normal: endpoint.normal,
            },
        );
        ensure_not_cancelled(cancel, CancelCheckpoint::BeforeDab)?;
        let moved = self.dab(&Dab {
            center,
            radius: step.radius,
            strength: step.strength,
            view: step.dir,
            mode: step.mode,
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
            self.raycast_visible_for_brush_with_cancel(step.origin, step.dir, constraints, cancel)?;
        ensure_not_cancelled(cancel, CancelCheckpoint::Finish)?;
        self.stroke_path = match (current_hit, self.hit_triangle) {
            (Some((hit, normal)), Some(triangle)) => Some(StrokePathState {
                origin: step.origin,
                dir: step.dir,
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
            Some(current_hit.unwrap_or((endpoint.point, endpoint.normal))),
            true,
        ))
    }

    fn step_endpoint<C: Cancellation>(
        &mut self,
        context: &StepContext<'_>,
        cancel: &C,
    ) -> Result<Option<StepEndpoint>, C::Error> {
        let step = context.step;
        let endpoint_hit = self.raycast_visible_for_brush_with_cancel(
            step.origin,
            step.dir,
            context.constraints,
            cancel,
        )?;
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        let Some((point, normal)) = endpoint_hit else {
            // A miss means the pointer left the surface: drop the sweep.
            self.stroke_path = None;
            self.dab_axis = None;
            return Ok(None);
        };
        let Some(triangle) = self.hit_triangle else {
            self.stroke_path = None;
            return Ok(None);
        };
        Ok(Some(StepEndpoint {
            point,
            normal,
            triangle,
        }))
    }

    fn reset_path_for_interval(&mut self, constraints: SculptRayConstraints<'_>) {
        if let Some(previous) = self.stroke_path {
            let both_finite = previous.far.is_finite() && constraints.far.is_finite();
            if !both_finite
                && (previous.near != constraints.near || previous.far != constraints.far)
            {
                self.stroke_path = None;
            }
        }
    }

    fn trace_step_path<C: Cancellation>(
        &mut self,
        previous: StrokePathState,
        context: &StepContext<'_>,
        endpoint: StepEndpoint,
        cancel: &C,
    ) -> Result<PathTrace, C::Error> {
        let trace_context = PathTraceContext {
            previous,
            ray: PathRay {
                origin: context.step.origin,
                dir: context.step.dir,
                constraints: context.constraints,
            },
            scale: PathScale {
                radius: context.step.radius,
                spacing: context.spacing,
            },
        };
        self.trace_path(trace_context, endpoint, cancel)
    }

    fn stationary_step_result<C: Cancellation>(
        &mut self,
        context: &StepContext<'_>,
        endpoint: StepEndpoint,
        continuous: bool,
        cancel: &C,
    ) -> Result<(Vec<u32>, Option<(DVec3, DVec3)>, bool), C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        self.dab_path.clear();
        if !continuous {
            self.stroke_path = None;
            self.dab_axis = None;
            return Ok((Vec::new(), None, false));
        }
        let view_axis = self
            .stroke_path
            .map_or(context.step.dir, |state| state.view_axis);
        // Pointer did not move along the surface; a still hand doses via hold.
        self.stroke_path = Some(StrokePathState {
            origin: context.step.origin,
            dir: context.step.dir,
            view_axis,
            hit: endpoint.point,
            normal: endpoint.normal,
            triangle: endpoint.triangle,
            near: context.constraints.near,
            far: context.constraints.far,
        });
        Ok((Vec::new(), Some((endpoint.point, endpoint.normal)), false))
    }

    fn apply_step_dab_axis(
        &mut self,
        context: &StepContext<'_>,
        view_axis: DVec3,
        swept: bool,
        target: StepTarget,
    ) {
        let step = context.step;
        if swept {
            self.dab_path_spacing = context.spacing;
            // The knife reads each segment's bearing; keep the travel on the view plane.
            let travel = target.center - self.dab_path[0].point;
            let on_plane = travel - (view_axis * travel.dot(view_axis));
            if on_plane.length() > 1e-9 {
                self.dab_axis_memory = Some(on_plane.normalize_or_zero());
            }
            self.dab_axis = self.dab_axis_memory;
        } else {
            let along_view =
                step.dir - (target.endpoint_normal * step.dir.dot(target.endpoint_normal));
            self.dab_axis = self.dab_axis.or(self.dab_axis_memory).or_else(|| {
                (along_view.length() > 1e-9).then(|| along_view * (1.0 / along_view.length()))
            });
        }
    }

    fn trace_path<C: Cancellation>(
        &mut self,
        context: PathTraceContext<'_>,
        end: StepEndpoint,
        cancel: &C,
    ) -> Result<PathTrace, C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        let previous = context.previous;
        let radius = context.scale.radius;
        let sample_step = (radius * PATH_SAMPLE_SHARE).max(MIN_SPACING_MM);
        let reach = Self::step_reach_mm(radius).max(sample_step);
        let travel = (end.point - previous.hit).length();
        if !travel.is_finite() {
            return Ok(PathTrace::TooFar);
        }
        let mut last = PathPoint {
            amount: 0.0,
            hit: previous.hit,
            normal: previous.normal,
        };
        let mut start_triangle = previous.triangle;
        let mut stretch = travel;
        if travel > reach {
            let mut amount = 1.0 - reach / travel;
            let mut start = None;
            for _ in 0..STRETCH_START_TRIES {
                ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
                let Some(hit) = self.path_ray_hit(&context, amount, cancel)? else {
                    break;
                };
                let span = (end.point - hit.hit).length();
                if span <= reach {
                    start = Some((
                        PathPoint {
                            amount,
                            hit: hit.hit,
                            normal: hit.normal,
                        },
                        hit.triangle,
                        span,
                    ));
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
        self.trace_path_samples(
            &context,
            end,
            cancel,
            PathSampling {
                last,
                start_triangle,
                stretch,
                sample_step,
            },
        )
    }

    fn trace_path_samples<C: Cancellation>(
        &mut self,
        context: &PathTraceContext<'_>,
        end: StepEndpoint,
        cancel: &C,
        sampling: PathSampling,
    ) -> Result<PathTrace, C::Error> {
        let PathSampling {
            last,
            start_triangle,
            stretch,
            sample_step,
        } = sampling;
        self.dab_path.push(PathSample {
            point: last.hit,
            triangle: start_triangle,
        });
        let first = last.amount;
        let count = ((stretch / sample_step).ceil() as usize).max(1);
        let mut last = last;
        for index in 1..=count {
            ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
            let amount = first + (1.0 - first) * index as f64 / count as f64;
            let next = if index == count {
                PathHit {
                    amount,
                    hit: end.point,
                    normal: end.normal,
                    triangle: end.triangle,
                }
            } else {
                let Some(hit) = self.path_ray_hit(context, amount, cancel)? else {
                    return Ok(PathTrace::Broken);
                };
                hit
            };
            if !self.join_path(
                context,
                PathJoin {
                    from: last,
                    to: next,
                    depth: PATH_REFINE_DEPTH,
                },
                cancel,
            )? {
                return Ok(PathTrace::Broken);
            }
            last = PathPoint {
                amount: next.amount,
                hit: next.hit,
                normal: next.normal,
            };
        }
        ensure_not_cancelled(cancel, CancelCheckpoint::Finish)?;
        Ok(PathTrace::Continuous)
    }

    fn path_ray_hit<C: Cancellation>(
        &mut self,
        context: &PathTraceContext<'_>,
        amount: f64,
        cancel: &C,
    ) -> Result<Option<PathHit>, C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::PathRaycast)?;
        let previous = context.previous;
        let PathRay {
            origin,
            dir,
            constraints,
        } = context.ray;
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
        )?
        else {
            return Ok(None);
        };
        ensure_not_cancelled(cancel, CancelCheckpoint::PathRaycast)?;
        let Some(triangle) = self.hit_triangle else {
            return Ok(None);
        };
        Ok(Some(PathHit {
            amount,
            hit,
            normal,
            triangle,
        }))
    }

    fn join_path<C: Cancellation>(
        &mut self,
        context: &PathTraceContext<'_>,
        join: PathJoin,
        cancel: &C,
    ) -> Result<bool, C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        let PathJoin { from, to, depth } = join;
        let radius = context.scale.radius;
        let spacing = context.scale.spacing;
        if Self::hits_are_continuous((from.hit, from.normal), to.hit, to.normal, radius, spacing) {
            self.dab_path.push(PathSample {
                point: to.hit,
                triangle: to.triangle,
            });
            return Ok(true);
        }
        if depth == 0 {
            return Ok(false);
        }
        let amount = f64::midpoint(from.amount, to.amount);
        let Some(hit) = self.path_ray_hit(context, amount, cancel)? else {
            return Ok(false);
        };
        if !self.join_path(
            context,
            PathJoin {
                from,
                to: hit,
                depth: depth - 1,
            },
            cancel,
        )? {
            return Ok(false);
        }
        self.join_path(
            context,
            PathJoin {
                from: PathPoint {
                    amount,
                    hit: hit.hit,
                    normal: hit.normal,
                },
                to,
                depth: depth - 1,
            },
            cancel,
        )
    }
}
