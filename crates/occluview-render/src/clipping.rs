//! Cross-section clipping: `dot(p, normal) - distance < 0` is cut away;
//! `enabled = 0` renders unclipped.

use bytemuck::{Pod, Zeroable};

/// Half-space clip plane matching WGSL `ClipPlane`; `dot(p, normal) - distance < 0` is cut away.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct ClipPlane {
    /// Unit-length plane normal.
    pub normal: [f32; 3],
    /// Signed offset from the origin along `normal`.
    pub distance: f32,
    /// `0` disables clipping; nonzero clips.
    pub enabled: u32,
    /// Trailing bytes that no shader reads; keeps the buffer at 32 bytes.
    pub pad: [u32; 3],
}

impl ClipPlane {
    /// A disabled plane: `+Z` normal, zero distance.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            normal: [0.0, 0.0, 1.0],
            distance: 0.0,
            enabled: 0,
            pad: [0, 0, 0],
        }
    }

    /// Enable a plane from an unnormalized `normal`; `distance` is along the
    /// normalized normal, and a near-zero or non-finite normal falls back to `+Z`.
    /// A non-finite distance falls back to zero.
    #[must_use]
    pub fn new(normal: [f32; 3], distance: f32) -> Self {
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let n = if len.is_finite() && len > 1e-6 {
            [normal[0] / len, normal[1] / len, normal[2] / len]
        } else if !len.is_finite() && normal.iter().all(|component| component.is_finite()) {
            let scale = normal[0].abs().max(normal[1].abs()).max(normal[2].abs());
            let scaled = [normal[0] / scale, normal[1] / scale, normal[2] / scale];
            let scaled_len =
                (scaled[0] * scaled[0] + scaled[1] * scaled[1] + scaled[2] * scaled[2]).sqrt();
            [
                scaled[0] / scaled_len,
                scaled[1] / scaled_len,
                scaled[2] / scaled_len,
            ]
        } else {
            [0.0, 0.0, 1.0]
        };
        let distance = if distance.is_finite() { distance } else { 0.0 };
        Self {
            normal: n,
            distance,
            enabled: 1,
            pad: [0, 0, 0],
        }
    }
}

impl Default for ClipPlane {
    fn default() -> Self {
        Self::disabled()
    }
}

/// Clip plane plus cap styling for a cut view.
#[derive(Clone, Debug)]
pub struct CutViewSpec {
    /// Half-space clip plane; disabled by default.
    pub plane: ClipPlane,
    /// RGBA sRGB 0..1 fill for the cut-surface cap.
    pub cap_color: [f32; 4],
    /// Skip the stencil-cap passes: clipped draw only. For previews and point clouds.
    pub show_hollow: bool,
}

impl Default for CutViewSpec {
    fn default() -> Self {
        Self {
            plane: ClipPlane::disabled(),
            cap_color: [0.910, 0.298, 0.294, 1.0],
            show_hollow: false,
        }
    }
}

/// Square cap of side `2 * half_extent` in `plane`, centered on `center`'s
/// projection; `plane.normal` must be unit length.
#[must_use]
pub fn cap_quad(
    plane: &ClipPlane,
    center: [f32; 3],
    half_extent: f32,
) -> (Vec<[f32; 3]>, Vec<u32>) {
    let normal = plane.normal;
    let offset = center.iter().zip(normal).map(|(a, b)| a * b).sum::<f32>() - plane.distance;
    let origin = std::array::from_fn::<_, 3, _>(|axis| center[axis] - normal[axis] * offset);
    let (u, v) = plane_basis::orthonormal_basis(&plane.normal);
    let h = half_extent;
    let c0 = [
        origin[0] + h * (u[0] + v[0]),
        origin[1] + h * (u[1] + v[1]),
        origin[2] + h * (u[2] + v[2]),
    ];
    let c1 = [
        origin[0] + h * (u[0] - v[0]),
        origin[1] + h * (u[1] - v[1]),
        origin[2] + h * (u[2] - v[2]),
    ];
    let c2 = [
        origin[0] + h * (-u[0] - v[0]),
        origin[1] + h * (-u[1] - v[1]),
        origin[2] + h * (-u[2] - v[2]),
    ];
    let c3 = [
        origin[0] + h * (-u[0] + v[0]),
        origin[1] + h * (-u[1] + v[1]),
        origin[2] + h * (-u[2] + v[2]),
    ];
    (vec![c0, c1, c2, c3], vec![0, 1, 2, 0, 2, 3])
}

mod plane_basis {
    pub(super) fn orthonormal_basis(normal: &[f32; 3]) -> ([f32; 3], [f32; 3]) {
        let helper = if normal[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let u = normalize(&cross(normal, &helper));
        let v = cross(normal, &u);
        (u, v)
    }

    fn cross(a: &[f32; 3], b: &[f32; 3]) -> [f32; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn normalize(a: &[f32; 3]) -> [f32; 3] {
        let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if !len.is_finite() || len < 1e-6 {
            return [0.0, 0.0, 1.0];
        }
        [a[0] / len, a[1] / len, a[2] / len]
    }
}

#[cfg(test)]
mod tests;
