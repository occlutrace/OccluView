use super::*;
use std::sync::atomic::AtomicBool;

use super::super::{diag, visible_ray};

/// Travel one dab footprint stands for, as a share of the brush radius; it
/// sizes remesh work by area crossed, not by material dose.
const KNIFE_SPACING_SHARE: f64 = 0.10;
const BALL_SPACING_SHARE: f64 = 0.15;
/// Floor for dab spacing and path sampling, millimetres.
const MIN_SPACING_MM: f64 = 0.03;

/// Remesh budget spacing along the travel path for `tip` at `radius_mm`, mm.
/// The knife has a narrower footprint, so its swept path needs denser remesh
/// work. The floor keeps budget estimates finite for tiny brushes.
#[must_use]
pub fn tip_dab_spacing_mm(tip: TipStamp, radius_mm: f64) -> f64 {
    let share = match tip {
        TipStamp::Knife => KNIFE_SPACING_SHARE,
        TipStamp::Ball | TipStamp::Cylinder => BALL_SPACING_SHARE,
    };
    (radius_mm.abs() * share).max(MIN_SPACING_MM)
}

/// Path samples as a share of the radius. Between samples the step reads the
/// surface as a straight chord; half a radius keeps that chord under the
/// footprint on a curved surface.
const PATH_SAMPLE_SHARE: f64 = 0.5;
/// Step travel in millimetres: `STEP_TRAVEL_MM` capped by
/// `MAX_STEP_TRAVEL_SHARE` radii, then floored at `MIN_STEP_TRAVEL_SHARE`
/// radii, which wins above 1.5 mm radius.
const STEP_TRAVEL_MM: f64 = 3.0;
const MIN_STEP_TRAVEL_SHARE: f64 = 2.0;
const MAX_STEP_TRAVEL_SHARE: f64 = 4.0;
/// Attempts to find the start of the last sweepable tail of a long pointer
/// jump. Interpolated rays do not move linearly over the surface, so retries
/// move the start toward the endpoint by the ratio the surface span overshot.
const STRETCH_START_TRIES: usize = 3;
/// Bisection levels one sample interval may take before the path counts as
/// broken. Three levels follow a steep flank or a ridge at an eighth of the
/// sample spacing, finer than the continuity bound on any surface the
/// pointer can see, so only a real gap or a turn onto a facing sheet breaks.
const PATH_REFINE_DEPTH: u32 = 3;

/// How a traced path ended.
enum PathTrace {
    /// It reached this call's endpoint.
    Continuous,
    /// A sample missed the surface or crossed a gap; the prefix stands.
    Broken,
    /// The pointer travelled farther than one step may sweep and no reachable
    /// tail led to its endpoint.
    TooFar,
}


impl SculptSession {
    /// Travel one pointer step may sweep at this brush radius, millimetres.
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

    /// Apply one ray step: raycast, trace the path from the previous step,
    /// deform and remesh, then publish one journal slice. The caller sets
    /// elapsed brush time; `hold` stamps once at the current ray.
    #[allow(clippy::too_many_arguments)]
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

    /// One call is one step: it ends where the pointer is and reports
    /// `complete == true`; no work is carried to the next call.
    #[allow(clippy::too_many_arguments)]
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

    /// Cancellable form of [`Self::dab_at_ray_visible`]. `None` means a stop
    /// was observed and the caller must discard the session and its display
    /// mirror. `Some` with `hit == None` covers a ray miss, a missing hit
    /// triangle, and a path break, including one after an applied prefix.
    #[allow(clippy::too_many_arguments)]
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

    #[allow(clippy::too_many_arguments)]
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
        // Everything this call commits publishes as one journal slice, in
        // order.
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

    /// Break ray-path continuity without closing the active stroke or its
    /// undo record. Callers use this when pointer routing temporarily skips a
    /// sample, such as while a drag is over a UI overlay. The next ray starts
    /// with a fresh dab instead of sweeping across the skipped region.
    pub fn break_stroke_path(&mut self) {
        self.stroke_path = None;
        self.dab_path.clear();
        self.dab_path_spacing = 0.0;
        self.dab_axis = None;
    }

    /// Raycast, sweep from the previous step (or stamp once for a press or
    /// hold), then deform and remesh. Returns dirty vertices, the endpoint hit
    /// and whether a dab was attempted; a miss or break clears the path.
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_lines)]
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
            // A miss is "the pointer left the surface": the cursor must
            // clear, not stay on the last applied dab.
            self.stroke_path = None;
            self.dab_axis = None;
            return Ok((Vec::new(), None, false));
        };
        let Some(endpoint_triangle) = self.hit_triangle else {
            self.stroke_path = None;
            return Ok((Vec::new(), None, false));
        };
        // A camera interval that changed without both ends finite cannot be
        // interpolated across: the step restarts from this ray.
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
            // Travel too long to sweep restarts the stroke here, as a press.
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
            // The pointer did not move along the surface: nothing to sweep.
            // A still hand doses through the caller's hold command.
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
            // The knife reads each segment's own bearing inside the sweep; the
            // memory keeps the step's travel on the stable view plane for the
            // next press or hold.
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
            // The swept prefix is applied; the break itself starts a new
            // stroke segment on the next call.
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

    /// Sample the pointer path on the current surface from the previous step's
    /// end to this ray's hit into `dab_path`, using rays interpolated between
    /// the two pointer rays, so the path follows the surface the operator sees.
    /// A long jump starts at a bounded recent tail.
    #[allow(clippy::too_many_arguments)]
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

    /// The surface under the pointer ray `amount` of the way from the
    /// previous step's ray to this call's, with the face it hit.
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

    /// Append `to` after `from`. While the two hits are too far apart for one
    /// continuous stretch, the ray interval between them is bisected, so a
    /// steep flank or a ridge crossing keeps its path instead of breaking it.
    #[allow(clippy::too_many_arguments)]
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
