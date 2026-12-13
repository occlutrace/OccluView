use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// A vertex, `#[repr(C)]` so it uploads to the GPU verbatim via
/// `bytemuck::cast_slice`. Layout is position, normal, color, uv, 36 bytes, no
/// padding.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, Pod, Zeroable, PartialEq)]
pub struct Vertex {
    /// Position in OccluView's canonical frame, in millimeters.
    pub position: [f32; 3],
    /// Unit normal in the canonical frame. Zero when the file supplied none.
    pub normal: [f32; 3],
    /// Packed sRGBA.
    pub color: [u8; 4],
    pub uv: [f32; 2],
}

impl Vertex {
    /// Position only; normal zeroed, colour white, UV zeroed.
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

    #[inline]
    #[must_use]
    pub fn with_normal(mut self, normal: Vec3) -> Self {
        self.normal = normal.to_array();
        self
    }

    #[inline]
    #[must_use]
    pub fn with_color(mut self, rgba: [u8; 4]) -> Self {
        self.color = rgba;
        self
    }

    #[inline]
    #[must_use]
    pub fn with_uv(mut self, uv: [f32; 2]) -> Self {
        self.uv = uv;
        self
    }
}
