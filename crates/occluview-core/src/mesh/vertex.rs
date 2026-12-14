use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// `#[repr(C)]` GPU vertex; positions in millimeters.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable, PartialEq)]
pub struct Vertex {
    /// Position in millimeters.
    pub position: [f32; 3],
    /// Zero when missing; `Mesh::new` repairs non-empty triangle meshes, and
    /// `Mesh::new_for_preview` fills them only when no vertex has a usable normal.
    pub normal: [f32; 3],
    /// RGBA bytes; opaque white when missing.
    pub color: [u8; 4],
    /// Texture coordinates; zero when the file supplied none.
    pub uv: [f32; 2],
}

impl Default for Vertex {
    #[inline]
    fn default() -> Self {
        Self::at(Vec3::ZERO)
    }
}

impl Vertex {
    /// Vertex at `position` with a zero normal, white color and zero UV.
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

    /// Replace the color.
    #[inline]
    #[must_use]
    pub fn with_color(mut self, rgba: [u8; 4]) -> Self {
        self.color = rgba;
        self
    }

    /// Replace the UV coordinates.
    #[inline]
    #[must_use]
    pub fn with_uv(mut self, uv: [f32; 2]) -> Self {
        self.uv = uv;
        self
    }
}

#[cfg(test)]
mod tests;
