//! State machine for the interactive cut disc. [`CutFrameInput`] drives it and
//! [`CutUpdate`] reports the result; geometry helpers live in [`crate::cut::cut_geometry`].

use eframe::egui::Pos2;
use glam::Vec3;

use crate::cut::cut_geometry::{
    apply_drag, begin_drag, camera_keep_side, follow_plane_normal, hover_cursor, scale_radius,
    smooth_normal,
};

#[cfg(any(test, feature = "test-support"))]
mod test_support;

/// Default separator disc radius in millimeters; a domain value, not a layout step.
pub const DEFAULT_DISC_RADIUS_MM: f32 = 8.0_f32;

/// Minimum separator disc radius in millimeters; a domain value, not a layout step.
pub const MIN_DISC_RADIUS_MM: f32 = 2.0_f32;

/// Maximum separator disc radius in millimeters.
pub const MAX_DISC_RADIUS_MM: f32 = 60.0;

/// Radius multiplier per wheel notch.
pub(super) const RADIUS_WHEEL_STEP: f32 = 1.1;

/// Blend weight for smoothing the cut plane normal.
const NORMAL_SMOOTH_BLEND: f32 = 0.68;

/// Clip plane sign when the kept side faces the opposite normal.
const CLIP_KEEP_NEGATIVE_SIGN: f32 = -1.0;

/// Grab radius around the disc center in points.
pub(super) const CENTER_GRAB_RADIUS_PX: f32 = 14.0;

/// Grab radius around the disc rim in points.
pub(super) const RIM_GRAB_RADIUS_PX: f32 = 11.0;

/// Adjust the disc radius for a section-window zoom change.
pub fn radius_after_slice_zoom(radius_mm: f32, zoom_before: f32, zoom_after: f32) -> f32 {
    if !(radius_mm.is_finite()
        && zoom_before.is_finite()
        && zoom_after.is_finite()
        && zoom_before > 0.0
        && zoom_after > 0.0)
    {
        return radius_mm;
    }
    let wanted = radius_mm * (zoom_before / zoom_after).sqrt();
    if !wanted.is_finite() {
        return radius_mm;
    }
    wanted.clamp(MIN_DISC_RADIUS_MM, MAX_DISC_RADIUS_MM)
}

/// World pose of the separator disc: center, plane normal and radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscPose {
    /// Disc center in world space.
    pub center: Vec3,
    /// Unit plane normal (world).
    pub plane_normal: Vec3,
    /// Disc radius in millimeters.
    pub radius_mm: f32,
}

/// Principal-axis frame of the hit mesh's arch, in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArchFrame {
    /// Arch centroid in world space.
    pub centroid: Vec3,
    /// Greatest-variance axis, world space, unit length.
    pub axis0: Vec3,
    /// Second in-plane axis, world space, unit length.
    pub axis1: Vec3,
}

/// Surface hit under the pointer, with the raw triangle normal and optional arch frame.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceSample {
    /// Hit point in world space.
    pub point: Vec3,
    /// Raw (unsmoothed) averaged world surface normal at the hit triangle.
    pub normal: Vec3,
    /// The hit mesh's principal-axis frame; `None` for a point cloud or small mesh.
    pub arch_frame: Option<ArchFrame>,
}

/// Pointer cursor style for the cut disc interaction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CutCursor {
    /// Default arrow, no grabbable disc part under the pointer.
    #[default]
    Default,
    /// Open-hand cursor while the pointer is over a grabbable disc part.
    Grab,
    /// Closed-hand cursor while a disc drag is in progress.
    Grabbing,
}

/// Active pointer drag on a planted disc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DiscDrag {
    /// Center handle: translate the disc within the screen plane.
    Translate {
        /// Disc center when the drag began.
        center0: Vec3,
        /// Pointer ray origin when the drag began.
        ray_origin0: Vec3,
    },
    /// Rim handle: move the disc along its plane normal.
    PushPull {
        /// Disc center when the drag began.
        center0: Vec3,
        /// Pointer ray origin when the drag began.
        ray_origin0: Vec3,
    },
    /// Ctrl+drag: arcball-tilt the disc plane about its center.
    Tilt {
        /// Plane normal when the drag began.
        normal0: Vec3,
        /// Pointer position when the drag began.
        pointer0: Pos2,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum CutMode {
    Off,
    /// Armed and following the cursor; `pose` is `None` when the cursor is off the mesh.
    Follow {
        pose: Option<DiscPose>,
        smoothed_normal: Option<Vec3>,
    },
    /// Planted at a fixed world pose; F toggles `keep_positive`.
    Planted {
        pose: DiscPose,
        keep_positive: bool,
        drag: Option<DiscDrag>,
    },
}

/// Modifier key flags for a cut frame update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CutKeys(u8);

impl CutKeys {
    /// Ctrl held, which selects disc tilting on a press.
    pub const CTRL: Self = Self(1 << 0);
    /// Escape pressed, which steps the cut mode back.
    pub const ESCAPE: Self = Self(1 << 1);
    /// Flip pressed, which swaps the kept side of a planted disc.
    pub const FLIP: Self = Self(1 << 2);

    /// Build the flags from individual key booleans.
    pub const fn new(ctrl: bool, escape: bool, flip: bool) -> Self {
        let mut bits = 0u8;
        if ctrl {
            bits |= Self::CTRL.0;
        }
        if escape {
            bits |= Self::ESCAPE.0;
        }
        if flip {
            bits |= Self::FLIP.0;
        }
        Self(bits)
    }

    /// Whether Ctrl was held.
    pub const fn ctrl(self) -> bool {
        self.0 & Self::CTRL.0 != 0
    }

    /// Whether Escape was pressed.
    pub const fn escape(self) -> bool {
        self.0 & Self::ESCAPE.0 != 0
    }

    /// Whether the flip key was pressed.
    pub const fn flip(self) -> bool {
        self.0 & Self::FLIP.0 != 0
    }

    /// Return the flags with `flag` cleared.
    #[must_use]
    pub const fn without(self, flag: Self) -> Self {
        Self(self.0 & !flag.0)
    }
}

/// One frame of pointer, key and camera input for the cut manipulator.
#[derive(Clone, Copy, Debug)]
pub struct CutFrameInput {
    /// Pointer position in screen points.
    pub pointer: Option<Pos2>,
    /// Whether the pointer is over the viewport.
    pub over_viewport: bool,
    /// Primary button pressed this frame.
    pub primary_pressed: bool,
    /// Primary button held down.
    pub primary_down: bool,
    /// Modifier key flags active this frame.
    pub keys: CutKeys,
    /// Wheel travel in notches (`+` = scroll away).
    pub wheel_notches: f32,
    /// Camera eye position in world space.
    pub eye: Vec3,
    /// Camera viewing direction in world space.
    pub view_dir: Vec3,
    /// Camera right axis in world space.
    pub camera_right: Vec3,
    /// Camera up axis in world space.
    pub camera_up: Vec3,
    /// Pointer world-ray origin; in the orthographic viewer this tracks the cursor.
    pub ray_origin: Vec3,
    /// Surface sample under the pointer, when the pointer hits a mesh.
    pub surface_hit: Option<SurfaceSample>,
    /// Projected disc center in screen points, when visible.
    pub disc_center_screen: Option<Pos2>,
    /// Projected disc radius in screen points.
    pub disc_radius_screen: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CutUpdateFlags(u8);

impl CutUpdateFlags {
    const POSE_CHANGED: Self = Self(1 << 0);
    const CONSUMED_POINTER: Self = Self(1 << 1);
    const PLANTED: Self = Self(1 << 2);
    const UNPLANTED: Self = Self(1 << 3);
    const EXITED: Self = Self(1 << 4);

    const fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }

    fn insert(&mut self, flag: Self) {
        self.0 |= flag.0;
    }
}

/// Per-frame result flags and cursor reported by the cut manipulator.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CutUpdate {
    flags: CutUpdateFlags,
    /// Cursor style requested for this frame.
    pub cursor: CutCursor,
}

impl CutUpdate {
    /// Whether the disc pose changed this frame.
    pub fn pose_changed(self) -> bool {
        self.flags.contains(CutUpdateFlags::POSE_CHANGED)
    }

    /// The cut consumed the pointer this frame (gate camera orbit/pan/retarget).
    pub fn consumed_pointer(self) -> bool {
        self.flags.contains(CutUpdateFlags::CONSUMED_POINTER)
    }

    /// Whether the disc was planted this frame.
    pub fn planted(self) -> bool {
        self.flags.contains(CutUpdateFlags::PLANTED)
    }

    /// Whether a planted disc returned to follow mode this frame.
    pub fn unplanted(self) -> bool {
        self.flags.contains(CutUpdateFlags::UNPLANTED)
    }

    /// Whether the cut tool left the follow mode this frame.
    pub fn exited(self) -> bool {
        self.flags.contains(CutUpdateFlags::EXITED)
    }

    fn mark_pose_changed(&mut self) {
        self.flags.insert(CutUpdateFlags::POSE_CHANGED);
    }

    /// Set or clear the pose-changed flag.
    pub fn set_pose_changed(&mut self, value: bool) {
        if value {
            self.flags.insert(CutUpdateFlags::POSE_CHANGED);
        } else {
            self.flags = CutUpdateFlags(self.flags.0 & !CutUpdateFlags::POSE_CHANGED.0);
        }
    }

    fn mark_consumed_pointer(&mut self) {
        self.flags.insert(CutUpdateFlags::CONSUMED_POINTER);
    }

    fn mark_planted(&mut self) {
        self.flags.insert(CutUpdateFlags::PLANTED);
    }

    fn mark_unplanted(&mut self) {
        self.flags.insert(CutUpdateFlags::UNPLANTED);
    }

    fn mark_exited(&mut self) {
        self.flags.insert(CutUpdateFlags::EXITED);
    }
}

/// Cut disc state machine: armed follow mode, planted disc and radius.
#[derive(Clone, Debug, PartialEq)]
pub struct CutManipulator {
    mode: CutMode,
    radius_mm: f32,
}

struct PlantedState {
    pose: DiscPose,
    keep_positive: bool,
    drag: Option<DiscDrag>,
}

impl Default for CutManipulator {
    fn default() -> Self {
        Self {
            mode: CutMode::Off,
            radius_mm: DEFAULT_DISC_RADIUS_MM,
        }
    }
}

impl CutManipulator {
    /// Arm the tool in follow mode with no pose.
    pub fn arm(&mut self) {
        self.mode = CutMode::Follow {
            pose: None,
            smoothed_normal: None,
        };
    }

    /// Clamp `radius_mm` if finite, then arm the tool in follow mode.
    pub fn arm_with_radius(&mut self, radius_mm: f32) {
        if radius_mm.is_finite() {
            self.radius_mm = radius_mm.clamp(MIN_DISC_RADIUS_MM, MAX_DISC_RADIUS_MM);
        }
        self.arm();
    }

    /// Turn the cut tool off and drop its pose.
    pub fn disarm(&mut self) {
        self.mode = CutMode::Off;
    }

    /// Cancel an active drag, restoring the pose from before it; reports whether one was canceled.
    pub fn cancel_pointer_gesture(&mut self) -> bool {
        let CutMode::Planted { pose, drag, .. } = &mut self.mode else {
            return false;
        };
        let Some(drag) = drag.take() else {
            return false;
        };
        match drag {
            DiscDrag::Translate { center0, .. } | DiscDrag::PushPull { center0, .. } => {
                pose.center = center0;
            }
            DiscDrag::Tilt { normal0, .. } => pose.plane_normal = normal0,
        }
        true
    }

    /// Plant the disc at `pose` with the given kept side; invalid poses are ignored.
    pub fn plant_pose(&mut self, pose: DiscPose, keep_positive: bool) {
        if !pose_is_valid(&pose) {
            return;
        }
        self.radius_mm = pose.radius_mm;
        self.mode = CutMode::Planted {
            pose,
            keep_positive,
            drag: None,
        };
    }

    /// Set the disc radius while active; reports whether the radius changed.
    pub fn set_radius_mm(&mut self, radius_mm: f32) -> bool {
        if !self.is_active()
            || !radius_mm.is_finite()
            || radius_mm <= 0.0
            || self.radius_mm.to_bits() == radius_mm.to_bits()
        {
            return false;
        }
        let pose = match &mut self.mode {
            CutMode::Follow { pose, .. } => pose.as_mut(),
            CutMode::Planted { pose, .. } => Some(pose),
            CutMode::Off => None,
        };
        self.radius_mm = radius_mm;
        if let Some(pose) = pose {
            pose.radius_mm = radius_mm;
        }
        true
    }

    /// Whether the tool is armed in follow or planted mode.
    pub fn is_active(&self) -> bool {
        !matches!(self.mode, CutMode::Off)
    }

    /// Whether the disc is planted at a fixed world pose.
    pub fn is_planted(&self) -> bool {
        matches!(self.mode, CutMode::Planted { .. })
    }

    /// Current disc pose, or `None` when inactive or off the mesh.
    pub fn pose(&self) -> Option<DiscPose> {
        match &self.mode {
            CutMode::Planted { pose, .. } => Some(*pose),
            CutMode::Follow { pose, .. } => *pose,
            CutMode::Off => None,
        }
    }

    /// Current disc radius in millimeters.
    pub fn radius_mm(&self) -> f32 {
        self.radius_mm
    }

    /// The clip plane as `(normal, distance)`, normal toward the kept side.
    pub fn clip(&self, eye: Vec3) -> Option<(Vec3, f32)> {
        let (pose, keep_positive) = match &self.mode {
            CutMode::Planted {
                pose,
                keep_positive,
                ..
            } => (*pose, *keep_positive),
            CutMode::Follow {
                pose: Some(pose), ..
            } => (*pose, camera_keep_side(pose, eye)),
            _ => return None,
        };
        let sign = if keep_positive {
            1.0
        } else {
            CLIP_KEEP_NEGATIVE_SIGN
        };
        let normal = (pose.plane_normal * sign).normalize_or_zero();
        if normal.length_squared() <= f32::EPSILON {
            return None;
        }
        Some((normal, normal.dot(pose.center)))
    }

    /// Advance the state machine by one input frame and return its result flags.
    pub fn update(&mut self, input: &CutFrameInput) -> CutUpdate {
        let mut out = CutUpdate::default();
        let mode = std::mem::replace(&mut self.mode, CutMode::Off);
        self.mode = match mode {
            CutMode::Off => CutMode::Off,
            CutMode::Follow {
                pose,
                smoothed_normal,
            } => self.step_follow(pose, smoothed_normal, input, &mut out),
            CutMode::Planted {
                pose,
                keep_positive,
                drag,
            } => self.step_planted(
                PlantedState {
                    pose,
                    keep_positive,
                    drag,
                },
                input,
                &mut out,
            ),
        };
        out
    }

    fn step_follow(
        &mut self,
        pose: Option<DiscPose>,
        smoothed_normal: Option<Vec3>,
        input: &CutFrameInput,
        out: &mut CutUpdate,
    ) -> CutMode {
        if input.keys.escape() {
            out.mark_exited();
            out.set_pose_changed(pose.is_some());
            return CutMode::Off;
        }
        if input.wheel_notches.is_finite() && input.wheel_notches != 0.0 {
            let next = scale_radius(self.radius_mm, input.wheel_notches);
            if next.to_bits() != self.radius_mm.to_bits() {
                self.radius_mm = next;
                out.mark_pose_changed();
            }
        }
        let Some(sample) = input.surface_hit.filter(|sample| sample.point.is_finite()) else {
            if pose.is_some() {
                out.mark_pose_changed();
            }
            return CutMode::Follow {
                pose: None,
                smoothed_normal,
            };
        };
        let raw = follow_plane_normal(
            sample.arch_frame,
            sample.point,
            sample.normal,
            input.view_dir,
            input.camera_right,
        );
        let smoothed = smooth_normal(smoothed_normal, raw, NORMAL_SMOOTH_BLEND);
        let new_pose = DiscPose {
            center: sample.point,
            plane_normal: smoothed,
            radius_mm: self.radius_mm,
        };
        if input.primary_pressed && input.over_viewport {
            let keep_positive = camera_keep_side(&new_pose, input.eye);
            out.mark_planted();
            out.mark_pose_changed();
            out.mark_consumed_pointer();
            out.cursor = CutCursor::Grabbing;
            return CutMode::Planted {
                pose: new_pose,
                keep_positive,
                drag: None,
            };
        }
        if pose != Some(new_pose) {
            out.mark_pose_changed();
        }
        CutMode::Follow {
            pose: Some(new_pose),
            smoothed_normal: Some(smoothed),
        }
    }

    fn step_planted(
        &mut self,
        state: PlantedState,
        input: &CutFrameInput,
        out: &mut CutUpdate,
    ) -> CutMode {
        let PlantedState {
            pose: prev_pose,
            mut keep_positive,
            mut drag,
        } = state;
        if input.keys.escape() {
            out.mark_unplanted();
            out.mark_pose_changed();
            return CutMode::Follow {
                pose: None,
                smoothed_normal: None,
            };
        }
        let mut pose = prev_pose;
        if input.keys.flip() {
            keep_positive = !keep_positive;
            out.mark_pose_changed();
        }
        if input.wheel_notches.is_finite() && input.wheel_notches != 0.0 {
            let next = scale_radius(pose.radius_mm, input.wheel_notches);
            if next.to_bits() != pose.radius_mm.to_bits() {
                self.radius_mm = next;
                pose.radius_mm = next;
                out.mark_pose_changed();
            }
        }
        match drag {
            None => {
                if input.primary_pressed && input.over_viewport {
                    if let Some(begun) = begin_drag(&pose, input) {
                        drag = Some(begun);
                        out.mark_consumed_pointer();
                        out.cursor = CutCursor::Grabbing;
                    }
                } else {
                    out.cursor = hover_cursor(&pose, input);
                }
            }
            Some(active) => {
                out.mark_consumed_pointer();
                out.cursor = CutCursor::Grabbing;
                if input.primary_down {
                    apply_drag(&mut pose, active, input);
                    self.radius_mm = pose.radius_mm;
                } else {
                    drag = None;
                }
            }
        }
        if pose != prev_pose {
            out.mark_pose_changed();
        }
        CutMode::Planted {
            pose,
            keep_positive,
            drag,
        }
    }
}

/// Whether a pose has a finite center, non-zero finite normal, and positive finite radius.
pub fn pose_is_valid(pose: &DiscPose) -> bool {
    pose.center.is_finite()
        && pose.plane_normal.is_finite()
        && pose.plane_normal.length_squared() > f32::EPSILON
        && pose.radius_mm.is_finite()
        && pose.radius_mm > 0.0
}

/// Whether two poses differ beyond the position, normal and radius tolerances.
pub fn pose_moved(a: &DiscPose, b: &DiscPose) -> bool {
    /// Position tolerance for treating two posed discs as equal, in millimeters.
    const POS_EPS: f32 = 1.0e-4;

    /// Normal tolerance for treating two posed discs as equal.
    const NORMAL_EPS: f32 = 1.0e-5;
    let a_finite = a.center.is_finite() && a.plane_normal.is_finite() && a.radius_mm.is_finite();
    let b_finite = b.center.is_finite() && b.plane_normal.is_finite() && b.radius_mm.is_finite();
    if !(a_finite && b_finite) {
        return a_finite != b_finite;
    }
    a.center.distance_squared(b.center) > POS_EPS * POS_EPS
        || a.plane_normal.dot(b.plane_normal) < 1.0 - NORMAL_EPS
        || (a.radius_mm - b.radius_mm).abs() > POS_EPS
}

#[cfg(test)]
mod tests;
