//! Sculpt brush cursor: display-only uniform blocks and the open tool profile
//! mesh, plus CPU counterparts of the shader falloff and of the cursor strength
//! curve.
//!
//! The cursor is not scene geometry: it never enters picking, export, or the
//! sculpt result.

use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use occluview_geometry::{
    stamp_weight, CYLINDER_PLATEAU, KNIFE_AXIS_MIN_LENGTH, KNIFE_CROSS_RADIUS_SHARE,
};

pub use occluview_geometry::TipStamp as SculptTipStamp;

/// Fraction of the radius that holds the cylinder weight at `1.0`.
#[allow(clippy::cast_possible_truncation)]
pub const SCULPT_CYLINDER_PLATEAU: f32 = CYLINDER_PLATEAU as f32;
/// Transverse semi-axis of the knife footprint, as a fraction of the radius.
#[allow(clippy::cast_possible_truncation)]
pub const SCULPT_KNIFE_CROSS_SHARE: f32 = KNIFE_CROSS_RADIUS_SHARE as f32;
const SEGMENTS: usize = 32;

pub(crate) const SCULPT_FEEDBACK_SHADER_SRC: &str = concat!(
    include_str!("../shaders/sculpt_field.wgsl"),
    include_str!("../shaders/sculpt_feedback.wgsl")
);

/// On-screen profile of the tool volume.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SculptToolShape {
    /// Tapered body used for the ball tip.
    Cone = 0,
    /// Straight-sided body.
    Cylinder = 1,
    /// Narrow body for the knife tip.
    Knife = 2,
}

/// Line style of the footprint rim.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SculptFeedbackStyle {
    /// Continuous rim line.
    Solid = 0,
    /// Rim broken into dashes.
    Dashed = 1,
}

/// Uniform block mirroring the brush fields read by the feedback shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SculptBrushUniform {
    /// World-space center of the footprint.
    pub center: [f32; 3],
    /// Footprint radius in world units.
    pub radius: f32,
    /// Surface normal at the hit point; orients the dashed rim.
    pub normal: [f32; 3],
    /// Tint strength; the shader multiplies it by `2.5` and the falloff field, then clamps to `0..=1`.
    pub intensity: f32,
    /// Knife travel direction; unused by the other tips.
    pub axis: [f32; 3],
    /// Tip stamp: `0` ball, `1` knife, `2` cylinder.
    pub tip: u32,
    /// Brush RGB tint; alpha is ignored.
    pub color: [f32; 4],
    /// `0` hides the footprint, any other value draws it.
    pub visible: u32,
    /// Width of the knife edge across its axis, as a fraction of the radius.
    pub knife_cross_share: f32,
    /// Fraction of the radius with full cylinder weight.
    pub cylinder_plateau: f32,
    /// Axis length at or below which the knife falls back to a ball.
    pub knife_axis_min_length: f32,
    /// Rim style: `0` solid, `1` dashed.
    pub edge_style: u32,
    /// Unused; part of the 96-byte uniform tail.
    pub padding_0: u32,
    /// Unused; part of the 96-byte uniform tail.
    pub padding_1: u32,
    /// Unused; part of the 96-byte uniform tail.
    pub padding_2: u32,
}

impl SculptBrushUniform {
    /// A no-op value used when the pointer has no valid surface hit.
    // The geometry crate stores this constant as f64; the display uniform carries f32.
    #[allow(clippy::cast_possible_truncation)]
    #[must_use]
    pub const fn hidden() -> Self {
        Self {
            center: [0.0; 3],
            radius: 1.0,
            normal: [0.0, 0.0, 1.0],
            intensity: 0.0,
            axis: [0.0; 3],
            tip: SculptTipStamp::Ball as u32,
            color: [0.0; 4],
            visible: 0,
            knife_cross_share: SCULPT_KNIFE_CROSS_SHARE,
            cylinder_plateau: SCULPT_CYLINDER_PLATEAU,
            knife_axis_min_length: KNIFE_AXIS_MIN_LENGTH as f32,
            edge_style: SculptFeedbackStyle::Solid as u32,
            padding_0: 0,
            padding_1: 0,
            padding_2: 0,
        }
    }
}

/// CPU counterpart of the WGSL `sculpt_brush_field`: same value for a finite
/// radius; returns 0 for a non-finite or non-positive radius.
#[allow(clippy::cast_possible_truncation)]
#[must_use]
pub fn sculpt_footprint_field(
    tip: SculptTipStamp,
    offset: [f32; 3],
    radius: f32,
    axis: [f32; 3],
) -> f32 {
    if !radius.is_finite() || radius <= 0.0 {
        return 0.0;
    }
    let offset = DVec3::new(
        f64::from(offset[0]),
        f64::from(offset[1]),
        f64::from(offset[2]),
    );
    let axis = DVec3::new(f64::from(axis[0]), f64::from(axis[1]), f64::from(axis[2]));
    let axis = (axis.is_finite() && axis.length() > KNIFE_AXIS_MIN_LENGTH).then_some(axis);
    stamp_weight(tip, offset, offset.length(), axis, f64::from(radius)) as f32
}

/// Uniform block for the display-only tool volume.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SculptToolUniform {
    /// Model matrix from the unit tool profile into world space.
    pub model: [f32; 16],
    /// Body RGB; alpha is ignored.
    pub color: [f32; 4],
    /// Overall body opacity; zero hides the volume.
    pub opacity: f32,
    /// Profile code: `0` cone, `1` cylinder, `2` knife.
    pub shape: u32,
    /// `x` invert and `y` flatten weights, each `0..=1`.
    pub action: [f32; 2],
}

impl SculptToolUniform {
    /// Returns a uniform that draws no tool volume.
    #[must_use]
    pub const fn hidden() -> Self {
        Self {
            model: IDENTITY,
            color: [0.0; 4],
            opacity: 0.0,
            shape: SculptToolShape::Cone as u32,
            action: [0.0; 2],
        }
    }
}

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0,
    0.0, 1.0, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    0.0, 0.0, 0.0, 1.0,
];

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct SculptToolVertex {
    position: [f32; 3],
    normal: [f32; 3],
}

pub(crate) fn tool_vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<SculptToolVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 12,
                shader_location: 1,
            },
        ],
    }
}

/// Vertices and indices of the open unit tube shared by every tool profile.
pub(crate) fn unit_tube_geometry() -> (Vec<SculptToolVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(SEGMENTS * 4);
    let mut indices = Vec::with_capacity(SEGMENTS * 6);
    for segment in 0..SEGMENTS {
        let next = (segment + 1) % SEGMENTS;
        let (x0, y0) = ring_point(segment);
        let (x1, y1) = ring_point(next);
        let start = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
        vertices.extend_from_slice(&[
            SculptToolVertex {
                position: [x0, y0, 0.0],
                normal: [x0, y0, 0.0],
            },
            SculptToolVertex {
                position: [x1, y1, 0.0],
                normal: [x1, y1, 0.0],
            },
            SculptToolVertex {
                position: [x1, y1, 1.0],
                normal: [x1, y1, 0.0],
            },
            SculptToolVertex {
                position: [x0, y0, 1.0],
                normal: [x0, y0, 0.0],
            },
        ]);
        indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
    }
    (vertices, indices)
}

fn ring_point(segment: usize) -> (f32, f32) {
    let angle = TAU * segment as f32 / SEGMENTS as f32;
    (angle.cos(), angle.sin())
}

fn normalized_strength(strength: f32) -> f32 {
    if strength.is_nan() {
        0.0
    } else if strength.is_infinite() {
        if strength.is_sign_positive() {
            1.0
        } else {
            0.0
        }
    } else {
        strength.clamp(0.0, 1.0)
    }
}

/// Tool length as a multiple of the brush radius, from `0.65` at zero strength
/// to `2.60` at full strength.
///
/// `strength` is clamped to `0..=1`; NaN and negative infinity map to the low
/// end and positive infinity to the high end.
#[must_use]
pub fn sculpt_tool_length(strength: f32) -> f32 {
    const MIN: f32 = 0.65;
    const MAX: f32 = 2.60;
    MIN + (MAX - MIN) * normalized_strength(strength)
}

/// Surface tint intensity in `0.035..=0.175`, rising with strength; the floor
/// keeps the cursor visible at zero strength.
///
/// `strength` is clamped to `0..=1`; NaN and negative infinity map to the low
/// end and positive infinity to the high end.
#[must_use]
pub fn sculpt_surface_light_intensity(strength: f32) -> f32 {
    0.035 + 0.14 * normalized_strength(strength).powf(1.2)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod gpu_tests;
