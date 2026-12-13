//! Per-mesh GPU uniform: model matrix, tint, opacity, display flags, and the
//! occlusal-contact paint ramp.
//!
//! Bound at group 1, binding 0; one uniform per mesh. Size is 400 bytes, a
//! multiple of 16 as WGSL requires:
//! - `model`                `[f32;16]`       64 bytes
//! - `tint`                  `[f32;4]`       16 bytes
//! - `opacity`                `f32`           4 bytes
//! - `has_texture`            `u32`           4 bytes
//! - `show_orientation`       `u32`           4 bytes
//! - `show_vertex_colors`     `u32`           4 bytes
//! - `show_texture`           `u32`           4 bytes
//! - `measured_map`           `u32`           4 bytes
//! - `contact_map`            `u32`           4 bytes
//! - `contact_field_width`    `f32`           4 bytes
//! - `contact_gap`           `[f32;4]`       16 bytes
//! - `contact_stops`         `[[f32;4];16]` 256 bytes
//! - `contact_stop_count`     `u32`           4 bytes
//! - `overlay_paint`          `u32`           4 bytes
//! - `contact_padding`       `[u32;2]`        8 bytes
//!
//! Stops are `(mm, L, a, b)` in Oklab, descending in mm, as
//! `occluview_contact::stop_table` produces; the ramp runs per fragment.

use bytemuck::{Pod, Zeroable};

/// Stops a contact ramp can carry, matching the shader's `array<vec4<f32>, 16>`.
pub const CONTACT_STOP_CAPACITY: usize = 16;

/// Per-mesh GPU uniform (see module docs for the full layout).
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct GpuMeshUniform {
    /// Column-major model matrix, as `Mat4::to_cols_array` produces it.
    pub model: [f32; 16],
    /// Linear-sRGB tint multiplied into the base color. Default white.
    pub tint: [f32; 4],
    /// Opacity 0..1.
    pub opacity: f32,
    /// 0 = use vertex colour; 1 = sample `mesh_texture` when `show_texture` and
    /// `show_vertex_colors` also allow it.
    pub has_texture: u32,
    /// 1 = orientation diagnostic: paint back-facing fragments solid red
    /// (the dental CAD "Show triangle orientation" convention).
    pub show_orientation: u32,
    /// 0 = shade with the neutral material instead of scan colour or texture.
    /// Display-only: mesh data, edits and exports keep the real colours.
    pub show_vertex_colors: u32,
    /// 0 = do not sample the attached texture; 1 = allow texture sampling.
    /// Independent of `show_vertex_colors`; both must be 1 to sample.
    pub show_texture: u32,
    /// 1 = this layer shows a measured colour map. It keeps its own hue, drops
    /// the tint, and keeps a reduced shade so form stays readable.
    pub measured_map: u32,
    /// 1 = this layer paints the occlusal contact field from `contact_stops`.
    /// Mutually exclusive with `measured_map`, because two measurements must not
    /// mix into one colour.
    pub contact_map: u32,
    /// Texels per row of the packed field texture, so the shader can turn a
    /// vertex index into a texture coordinate without `textureDimensions`.
    /// Must be >= 1 whenever `contact_map != 0`.
    pub contact_field_width: f32,
    /// `(widest painted gap mm, far-edge feather mm, 0, 0)`.
    ///
    /// The field is a signed distance: positive is a gap, zero is exact touch,
    /// negative is penetration depth. Values above the first element stay bare
    /// surface, and the paint feathers to nothing over the second element.
    pub contact_gap: [f32; 4],
    /// `(mm, L, a, b)` per stop in Oklab, descending in mm: the ramp's own
    /// numbers. Entries past `contact_stop_count` are inert.
    pub contact_stops: [[f32; 4]; CONTACT_STOP_CAPACITY],
    /// Stops actually in use. At least 1 whenever `contact_map != 0`, because
    /// the shader walks `stop_count - 1` spans.
    pub contact_stop_count: u32,
    /// 1 = this layer's overlay colours are paint, not a measurement. RGB is the
    /// paint colour and alpha is the weight mixed over the surface's own
    /// material, so alpha 0 leaves the surface unchanged.
    pub overlay_paint: u32,
    /// Explicit tail padding: brings the struct size to a multiple of 16, as
    /// WGSL requires of a uniform struct.
    pub contact_padding: [u32; 2],
}

impl GpuMeshUniform {
    /// The identity uniform: identity model matrix, white tint, full opacity,
    /// no texture, vertex colours shown, no contact field bound. The single-mesh
    /// draw path and `Default` use it.
    #[must_use]
    pub const fn identity() -> Self {
        // Column-major identity mat4.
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
            // Inert values keep the shader arithmetic defined if a caller binds
            // the field without filling the table: width 1, stop count 1,
            // zero-width gap.
            contact_field_width: 1.0,
            contact_gap: [0.0; 4],
            contact_stops: [[0.0; 4]; CONTACT_STOP_CAPACITY],
            contact_stop_count: 1,
            overlay_paint: 0,
            contact_padding: [0; 2],
        }
    }

    /// Enable contact painting and copy `stops` into the uniform, returning the
    /// number copied (at most `CONTACT_STOP_CAPACITY`). Stops are `(mm, L, a, b)`
    /// in Oklab, descending in mm. `paint_far_mm` is the widest painted gap and
    /// `far_fade_mm` the feather width. Non-finite values are stored as zero. An
    /// empty table or `field_width == 0` clears the paint and returns 0.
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
        // The shader reads this as `u32(max(width, 1.0))`, so callers pass the
        // texel count directly.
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

    /// Stop painting contact on this layer. The table is left in place: the
    /// shader never reads it while `contact_map == 0`, and a caller that
    /// toggles contacts on and off keeps the ramp it had.
    pub fn clear_contact_paint(&mut self) {
        self.contact_map = 0;
    }
}

/// Zero for a NaN or infinite value: a stop or gap edge that cannot be
/// compared would otherwise turn every fragment it touches into NaN.
const fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

/// A stop with every component finite.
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
