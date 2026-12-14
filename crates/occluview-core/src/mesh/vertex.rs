use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// `#[repr(C)]` GPU vertex, 36 bytes, no padding; positions in millimeters.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, Pod, Zeroable, PartialEq)]
pub struct Vertex {
    /// Position in millimeters.
    pub position: [f32; 3],
    /// Zero when the file supplied none; triangle meshes are repaired by `Mesh::new`.
    pub normal: [f32; 3],
    /// RGBA bytes; opaque white when the file supplied none.
    pub color: [u8; 4],
    /// Texture coordinates; zero when the file supplied none.
    pub uv: [f32; 2],
}

impl Vertex {
    /// Vertex at `position` with a zero normal, white color and zero texture coordinate.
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

    /// Replace the normal.
    #[inline]
    #[must_use]
    pub fn with_normal(mut self, normal: Vec3) -> Self {
        self.normal = normal.to_array();
        self
    }

    /// Replace the RGBA color.
    #[inline]
    #[must_use]
    pub fn with_color(mut self, rgba: [u8; 4]) -> Self {
        self.color = rgba;
        self
    }

    /// Replace the texture coordinate.
    #[inline]
    #[must_use]
    pub fn with_uv(mut self, uv: [f32; 2]) -> Self {
        self.uv = uv;
        self
    }
}
