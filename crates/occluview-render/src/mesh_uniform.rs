//! Per-mesh GPU uniform: model matrix, tint, opacity, display flags, and the
//! occlusal-contact paint ramp. Bound at group 1, binding 0; layout matches the
//! WGSL struct (400 bytes, 16-byte aligned).

use bytemuck::{Pod, Zeroable};

/// Stops a contact ramp can carry, matching the shader array length.
pub const CONTACT_STOP_CAPACITY: usize = 16;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct GpuMeshUniform {
    /// Column-major model matrix.
    pub model: [f32; 16],
    /// Linear-sRGB tint multiplied into the base colour.
    pub tint: [f32; 4],
    pub opacity: f32,
    /// 1 = sample `mesh_texture` when `show_texture` and `show_vertex_colors` allow it.
    pub has_texture: u32,
    /// 1 = paint back-facing fragments solid red.
    pub show_orientation: u32,
    /// 0 = shade with the neutral material instead of scan colour or texture.
    pub show_vertex_colors: u32,
    /// 0 = do not sample the attached texture; both this and `show_vertex_colors` must be 1.
    pub show_texture: u32,
    /// 1 = show a measured colour map: own hue, no tint, reduced shade.
    pub measured_map: u32,
    /// 1 = paint the occlusal contact field from `contact_stops`; not with `measured_map`.
    pub contact_map: u32,
    /// Texels per field-texture row; must be >= 1 when `contact_map != 0`.
    pub contact_field_width: f32,
    /// `(widest painted gap mm, far-edge feather mm, 0, 0)` over a signed distance field.
    pub contact_gap: [f32; 4],
    /// `(mm, L, a, b)` per stop in Oklab, descending in mm.
    pub contact_stops: [[f32; 4]; CONTACT_STOP_CAPACITY],
    /// Stops in use; at least 1 when `contact_map != 0`.
    pub contact_stop_count: u32,
    /// 1 = overlay colours are paint, not a measurement; alpha is the mix weight.
    pub overlay_paint: u32,
    /// Tail padding to a 16-byte multiple.
    pub contact_padding: [u32; 2],
}

impl GpuMeshUniform {
    /// The identity uniform, used by the single-mesh draw path and `Default`.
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

    /// Enable contact painting and copy `stops` into the uniform, returning the
    /// number copied (at most `CONTACT_STOP_CAPACITY`). An empty table or
    /// `field_width == 0` clears the paint and returns 0; non-finite values become zero.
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

/// Zero for a NaN or infinite value.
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
