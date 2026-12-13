use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// A vertex. `#[repr(C)]` so it can be uploaded to the GPU verbatim via
/// `bytemuck::cast_slice`.
///
/// Layout (36 bytes, no padding, max align 4):
/// - `position` `[f32;3]` @ 0
/// - `normal`   `[f32;3]` @ 12
/// - `color`    `[u8;4]`  @ 24
/// - `uv`       `[f32;2]` @ 28
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, Pod, Zeroable, PartialEq)]
pub struct Vertex {
    /// Position in OccluView's canonical frame, in millimeters.
    pub position: [f32; 3],
    /// Unit normal in the canonical frame. Zero when the file supplied none;
    /// the shader then shades with a fixed +Z normal.
    pub normal: [f32; 3],
    /// sRGBA color, packed 0..=255. Zero by default; `Vertex::at` sets opaque
    /// white.
    pub color: [u8; 4],
    /// Top-left texture coordinates. Zero when the vertex has no UV.
    pub uv: [f32; 2],
}

impl Vertex {
    /// Construct a vertex with position only (normal zeroed, color white,
    /// UV zeroed).
    #[inline]
    #[must_use]
    pub fn at(position: Vec3) -> Self {
        Self {
            position: position.to_array(),
            normal: [0.0; 3],
            color: [255, 255, 255, 255],
            uv: [0.0, 0.0],
        }
    }

    /// Set the unit normal in the canonical frame.
    #[inline]
    #[must_use]
    pub fn with_normal(mut self, normal: Vec3) -> Self {
        self.normal = normal.to_array();
        self
    }

    /// Set the packed sRGBA vertex colour.
    #[inline]
    #[must_use]
    pub fn with_color(mut self, rgba: [u8; 4]) -> Self {
        self.color = rgba;
        self
    }

    /// Set top-left texture coordinates.
    #[inline]
    #[must_use]
    pub fn with_uv(mut self, uv: [f32; 2]) -> Self {
        self.uv = uv;
        self
    }
}
