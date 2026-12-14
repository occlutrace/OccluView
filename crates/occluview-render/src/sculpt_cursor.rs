//! Sculpt brush cursor: display-only uniform blocks, tool profile mesh and CPU falloff helpers. Never scene geometry.

use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use occluview_geometry::{CYLINDER_PLATEAU, KNIFE_AXIS_MIN_LENGTH, KNIFE_CROSS_RADIUS_SHARE};

#[cfg(test)]
use glam::DVec3;
#[cfg(test)]
use occluview_geometry::stamp_weight;

pub(crate) use occluview_geometry::TipStamp as SculptTipStamp;

/// Fraction of the radius that holds the cylinder weight at `1.0`.
pub(crate) const SCULPT_CYLINDER_PLATEAU: f32 = CYLINDER_PLATEAU as f32;

/// Transverse semi-axis of the knife footprint, as a fraction of the radius.
pub(crate) const SCULPT_KNIFE_CROSS_SHARE: f32 = KNIFE_CROSS_RADIUS_SHARE as f32;

const SEGMENTS: usize = 32;

pub(crate) const SCULPT_FEEDBACK_SHADER_SRC: &str = concat!(
    include_str!("../shaders/sculpt_field.wgsl"),
    include_str!("../shaders/sculpt_feedback.wgsl")
);

/// On-screen profile of the tool volume.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SculptToolShape {
    /// Tapered profile with the narrow end set by the invert action.
    Cone = 0,
    /// Straight-walled profile at the full radius.
    Cylinder = 1,
    /// Tapered profile at `0.45` of the base radius unless flattened.
    Knife = 2,
}

/// Line style of the footprint rim.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SculptFeedbackStyle {
    /// Continuous rim line.
    Solid = 0,
    /// Rim line broken into dashes around the footprint.
    Dashed = 1,
}

/// Uniform block mirroring the brush fields read by the feedback shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SculptBrushUniform {
    /// Footprint center in world space.
    pub center: [f32; 3],
    /// Falloff radius in world units; the feedback shader clamps it to at least `0.0001`.
    pub radius: f32,
    /// Surface normal at the center; orients the dashed rim.
    pub normal: [f32; 3],
    /// Tint strength; the shader scales `2.5 * intensity * field` and clamps to `0..=1`.
    pub intensity: f32,
    /// Knife travel direction; unused by the other tips.
    pub axis: [f32; 3],
    /// Tip stamp: `0` ball, `1` knife, `2` cylinder.
    pub tip: u32,
    /// Rim and tint color; only RGB is read.
    pub color: [f32; 4],
    /// `0` hides the footprint, any other value draws it.
    pub visible: u32,
    /// Transverse semi-axis of the knife footprint as a fraction of the radius; must be positive.
    pub knife_cross_share: f32,
    /// Fraction of the radius over which the cylinder weight stays `1.0`.
    pub cylinder_plateau: f32,
    /// Minimum axis length before the knife uses the directional footprint.
    pub knife_axis_min_length: f32,
    /// Rim style: `0` solid, `1` dashed.
    pub edge_style: u32,
    /// Padding to the 96-byte uniform size; unread by the shader.
    pub padding_0: u32,
    /// Padding to the 96-byte uniform size; unread by the shader.
    pub padding_1: u32,
    /// Padding to the 96-byte uniform size; unread by the shader.
    pub padding_2: u32,
}

impl SculptBrushUniform {
    /// A no-op value used when the pointer has no valid surface hit.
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

/// CPU counterpart of the WGSL `sculpt_brush_field`; 0 for a non-positive or non-finite radius.
#[must_use]
#[cfg(test)]
pub(crate) fn sculpt_footprint_field(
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
    /// Column-major model matrix that places, scales and rotates the tube.
    pub model: [f32; 16],
    /// Body color; only RGB is read.
    pub color: [f32; 4],
    /// Shell opacity; `0` or less discards every fragment.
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

/// Tool length as a multiple of the brush radius; `strength` clamps to `0..=1` and NaN maps low.
#[must_use]
pub fn sculpt_tool_length(strength: f32) -> f32 {
    const MIN: f32 = 0.65;
    const MAX: f32 = 2.60;
    MIN + (MAX - MIN) * normalized_strength(strength)
}

/// Surface tint intensity rising with `strength`; the floor keeps the cursor visible at zero.
#[must_use]
pub fn sculpt_surface_light_intensity(strength: f32) -> f32 {
    0.035 + 0.14 * normalized_strength(strength).powf(1.2)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod gpu_tests;
