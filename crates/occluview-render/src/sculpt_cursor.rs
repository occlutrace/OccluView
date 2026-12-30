//! Sculpt brush cursor: display-only uniform blocks and tool profile mesh.

use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};

use occluview_geometry::{
    CYLINDER_PLATEAU, KNIFE_AXIS_MIN_LENGTH, KNIFE_CROSS_RADIUS_SHARE, TipStamp,
};

const SCULPT_CYLINDER_PLATEAU: f32 = CYLINDER_PLATEAU as f32;

const SCULPT_KNIFE_CROSS_SHARE: f32 = KNIFE_CROSS_RADIUS_SHARE as f32;

const SEGMENTS: usize = 32;
/// Axial rings let the shader draw curved profiles such as the Smooth dome.
const AXIAL_SEGMENTS: usize = 12;

pub(crate) const SCULPT_FEEDBACK_SHADER_SRC: &str = concat!(
    include_str!("../shaders/sculpt_field.wgsl"),
    include_str!("../shaders/sculpt_feedback.wgsl")
);

/// On-screen profile of the tool volume.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SculptToolShape {
    /// Ball tip: round cross-section with the narrow end set by the invert action.
    Cone = 0,
    /// Cylinder tip: flat-topped round cross-section.
    Cylinder = 1,
    /// Knife tip: narrow blade turned along the stroke axis.
    Knife = 2,
}

/// Line style of the footprint rim.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SculptFeedbackStyle {
    /// Continuous rim line.
    Solid = 0,
    /// Dashed rim line around the footprint.
    Dashed = 1,
}

/// Uniform block mirroring the brush fields read by the feedback shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SculptBrushUniform {
    /// Footprint center in world space.
    pub center: [f32; 3],
    /// Falloff radius in world units, clamped to at least `0.0001` by the shader.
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
    /// Knife uses the directional footprint only when the axis length exceeds this value.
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
            tip: TipStamp::Ball as u32,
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
    /// `1` draws Smooth's rounded dome, `0` the mode's body profile; mirrors WGSL `smoothing`.
    pub smooth: f32,
    /// Transverse semi-axis of the knife footprint as a fraction of the radius.
    pub knife_cross_share: f32,
    /// Full-weight plateau share of the cylinder footprint.
    pub cylinder_plateau: f32,
    /// Padding to the 112-byte uniform size; unread by the shader.
    pub padding_0: u32,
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
            smooth: 0.0,
            knife_cross_share: SCULPT_KNIFE_CROSS_SHARE,
            cylinder_plateau: SCULPT_CYLINDER_PLATEAU,
            padding_0: 0,
        }
    }
}

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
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

pub(crate) fn unit_tube_geometry() -> (Vec<SculptToolVertex>, Vec<u32>) {
    let columns = SEGMENTS + 1;
    let rows = AXIAL_SEGMENTS + 1;
    let mut vertices = Vec::with_capacity(columns * rows);
    let mut indices = Vec::with_capacity(SEGMENTS * AXIAL_SEGMENTS * 6);
    for row in 0..rows {
        let z = row as f32 / AXIAL_SEGMENTS as f32;
        for column in 0..columns {
            let (x, y) = ring_point(column % SEGMENTS);
            vertices.push(SculptToolVertex {
                position: [x, y, z],
                normal: [x, y, 0.0],
            });
        }
    }
    let columns_u32 = u32::try_from(columns).unwrap_or(u32::MAX);
    for row in 0..AXIAL_SEGMENTS {
        let base = u32::try_from(row * columns).unwrap_or(u32::MAX);
        for column in 0..SEGMENTS {
            let start = base + u32::try_from(column).unwrap_or(u32::MAX);
            let bottom_next = start + 1;
            let top = start + columns_u32;
            let top_next = top + 1;
            indices.extend_from_slice(&[start, bottom_next, top_next, start, top_next, top]);
        }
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
