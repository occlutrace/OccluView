//! Per-mesh GPU uniform; layout matches the WGSL struct at group 1, binding 0.

use bytemuck::{Pod, Zeroable};

/// Maximum stops the GPU stop table holds; matches the shader array length.
pub const CONTACT_STOP_CAPACITY: usize = 16;

/// Per-mesh GPU data mirrored by the `MeshUniform` WGSL struct.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct GpuMeshUniform {
    /// Model matrix in column-major order.
    pub model: [f32; 16],
    /// RGBA multiplier applied to the shaded surface.
    pub tint: [f32; 4],
    /// Layer opacity in `0.0..=1.0`.
    pub opacity: f32,
    /// 1 when a texture is bound; 0 otherwise.
    pub has_texture: u32,
    /// 1 = paint back-facing fragments red for orientation review.
    pub show_orientation: u32,
    /// 0 = ignore vertex colors and the attached texture, shading with the neutral material.
    pub show_vertex_colors: u32,
    /// 0 = do not sample the attached texture.
    pub show_texture: u32,
    /// 1 = shade with a measured deviation color map.
    pub measured_map: u32,
    /// 1 = paint the occlusal contact field from `contact_stops`.
    pub contact_map: u32,
    /// Texels per field-texture row; >= 1 when `contact_map != 0`.
    pub contact_field_width: f32,
    /// `(paint gate far edge mm, feather width mm, 0, 0)`; the paint weight falls
    /// from 1 at `far - feather` to 0 at the far edge.
    pub contact_gap: [f32; 4],
    /// `(mm, L, a, b)` per stop in Oklab, descending in mm.
    pub contact_stops: [[f32; 4]; CONTACT_STOP_CAPACITY],
    /// Stops in use; at least 1 so the shader walk stays in range.
    pub contact_stop_count: u32,
    /// 1 = overlay colors are paint, not a measurement.
    pub overlay_paint: u32,
    /// Padding rounding the struct size to a 16-byte multiple for the uniform layout.
    pub contact_padding: [u32; 2],
}

impl GpuMeshUniform {
    /// Return a uniform with an identity model matrix and default display flags.
    #[must_use]
    pub const fn identity() -> Self {
        const IDENTITY: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0, //
        ];
        Self {
            model: IDENTITY,
            tint: [1.0, 1.0, 1.0, 1.0],
            opacity: 1.0,
            has_texture: 0,
            show_orientation: 0,
            show_vertex_colors: 1,
            show_texture: 1,
            measured_map: 0,
            contact_map: 0,
            // Inert values keep the shader arithmetic defined if no table is bound.
            contact_field_width: 1.0,
            contact_gap: [0.0; 4],
            contact_stops: [[0.0; 4]; CONTACT_STOP_CAPACITY],
            contact_stop_count: 1,
            overlay_paint: 0,
            contact_padding: [0; 2],
        }
    }

    /// Enable contact painting from `stops` and return the number of stops stored,
    /// at most [`CONTACT_STOP_CAPACITY`]; stops beyond that are dropped. An empty
    /// table or `field_width == 0` clears the paint and returns 0.
    ///
    /// `field_width` is the texel count of one field-texture row, `paint_far_mm`
    /// the far edge of the painted band and `far_fade_mm` its feather width, in
    /// millimeters. Non-finite stops and edges are stored as 0; a negative feather
    /// width becomes 0.
    pub fn set_contact_paint(
        &mut self,
        field_width: u32,
        paint_far_mm: f32,
        far_fade_mm: f32,
        stops: &[[f32; 4]],
    ) -> usize {
        let copied = stops.len().min(CONTACT_STOP_CAPACITY);
        if copied == 0 || field_width == 0 {
            self.clear_contact_paint();
            return 0;
        }
        for (slot, stop) in self.contact_stops.iter_mut().enumerate() {
            *stop = if slot < copied {
                sanitize_stop(stops[slot])
            } else {
                [0.0; 4]
            };
        }
        // The shader reads this as `u32(max(width, 1.0))`.
        self.contact_field_width = field_width as f32;
        self.contact_gap = [
            finite_or_zero(paint_far_mm),
            finite_or_zero(far_fade_mm).max(0.0),
            0.0,
            0.0,
        ];
        self.contact_stop_count = copied as u32;
        self.contact_map = 1;
        copied
    }

    /// Stop painting contact on this layer; the stop table is left in place.
    pub fn clear_contact_paint(&mut self) {
        self.contact_map = 0;
    }
}

const fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

const fn sanitize_stop(stop: [f32; 4]) -> [f32; 4] {
    [
        finite_or_zero(stop[0]),
        finite_or_zero(stop[1]),
        finite_or_zero(stop[2]),
        finite_or_zero(stop[3]),
    ]
}

impl Default for GpuMeshUniform {
    fn default() -> Self {
        Self::identity()
    }
}

#[cfg(test)]
mod tests;
