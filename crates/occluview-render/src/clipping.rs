//! Cross-section clipping for the cut view: points with
//! `dot(p, normal) - distance < 0` are cut away, and `enabled = 0` renders
//! unclipped. `ClipPlane` is a 32-byte Pod uniform, bound at group 3 binding 0
//! in the mesh pipeline and group 2 binding 0 in the sculpt pipelines.
//!
//! For a solid cross-section the renderer runs a 3-pass stencil sequence before
//! the shaded draw: back faces increment the stencil, front faces decrement it,
//! then a cap polygon in the plane is drawn testing `stencil != 0`.
//! See `offscreen::Offscreen::render_with_cut_with_deadline`.

use bytemuck::{Pod, Zeroable};

/// A world-space clipping plane. 32 bytes, `#[repr(C)]`, Pod.
/// Fragments where `dot(world_pos, normal) - distance < 0` are discarded when
/// `enabled != 0`. Group 3 binding 0 in the mesh pipeline; group 2 binding 0 in
/// the sculpt pipelines.
///
/// std140 gives the `vec3` 16-byte alignment; `normal`, `distance` and
/// `enabled` occupy 20 bytes, and `pad: [u32; 3]` fills the remaining 12.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct ClipPlane {
    /// Unit-length plane normal (world space). Points away from the kept side.
    pub normal: [f32; 3],
    /// Signed distance from the origin along the normal. `distance = 0` puts
    /// the plane through the world origin; positive moves it along `+normal`.
    pub distance: f32,
    /// `0` = clipping disabled (identity render). `1` = clip active.
    pub enabled: u32,
    /// std140 trailing padding; zero in all constructors.
    pub pad: [u32; 3],
}

impl ClipPlane {
    /// A disabled plane (normal `+Z`, distance 0, `enabled = 0`): no clipping.
    /// Existing thumbnail and single-mesh render paths rely on this being the
    /// identity, so they are unaffected by the clip-plane binding.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            normal: [0.0, 0.0, 1.0],
            distance: 0.0,
            enabled: 0,
            pad: [0, 0, 0],
        }
    }

    /// Constructs an enabled plane from `normal` and `distance`. A zero-length
    /// or near-zero normal falls back to `+Z`; pass a real normal.
    #[must_use]
    pub fn new(normal: [f32; 3], distance: f32) -> Self {
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let n = if len > 1e-6 {
            [normal[0] / len, normal[1] / len, normal[2] / len]
        } else {
            [0.0, 0.0, 1.0]
        };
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

/// Configuration for a cut-view render. Owned by the app; passed to
/// [`crate::offscreen::Offscreen::render_with_cut_with_deadline`].
#[derive(Clone, Debug)]
pub struct CutViewSpec {
    /// The clipping plane. `enabled` is honored; set `0` for no cut.
    pub plane: ClipPlane,
    /// RGBA fill colour in sRGB 0..1 for the cut-surface cap. The target is
    /// `Rgba8Unorm` with no encode pass. Default is a warm gingiva pink.
    pub cap_color: [f32; 4],
    /// When `true`, skip the stencil-cap passes: only the clipped draw runs.
    /// Useful as a fast preview and for point clouds, which have no closed
    /// surface to cap.
    pub show_hollow: bool,
}

impl Default for CutViewSpec {
    fn default() -> Self {
        Self {
            plane: ClipPlane::disabled(),
            // Gingiva-warm pink #E84C4B as sRGB fractions. The target is
            // `Rgba8Unorm` and the shader encodes nothing, so this is what
            // reaches the screen.
            cap_color: [0.910, 0.298, 0.294, 1.0],
            show_hollow: false,
        }
    }
}

/// A square cap quad lying in `plane`: vertices at `center ± h·u ± h·v`, where
/// `u`/`v` are the orthonormal basis spanning the plane, after `center` is
/// projected onto it, plus indices `[0,1,2,0,2,3]`. The quad is oversized to
/// `half_extent` so the stencil test clips it to the cross-section; a
/// `half_extent` of 0 degenerates it.
///
/// Returns four positions and six `u32` indices.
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
    // Four corners of a square in the plane.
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

/// Plane-basis math for [`cap_quad`].
mod plane_basis {
    /// Two unit vectors spanning the plane perpendicular to `normal`.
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
        if len < 1e-6 {
            return [0.0, 0.0, 1.0];
        }
        [a[0] / len, a[1] / len, a[2] / len]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_plane_disabled_is_identity() {
        let c = ClipPlane::disabled();
        assert_eq!(c.enabled, 0);
    }

    #[test]
    fn clip_plane_normalizes() {
        let c = ClipPlane::new([0.0, 0.0, 5.0], 0.0);
        assert_eq!(c.normal, [0.0, 0.0, 1.0]);
        assert_eq!(c.enabled, 1);
    }

    #[test]
    fn clip_plane_zero_normal_falls_back_to_z() {
        let c = ClipPlane::new([0.0, 0.0, 0.0], 1.0);
        assert_eq!(c.normal, [0.0, 0.0, 1.0]);
        assert_eq!(c.distance, 1.0);
    }

    #[test]
    fn clip_plane_is_32_bytes_std140() {
        // Rust layout: normal (12) + distance (4) + enabled (4) + pad (12) = 32.
        // The Rust struct must match the std140 field offsets for the uniform
        // buffer to validate.
        assert_eq!(size_of::<ClipPlane>(), 32);
    }

    #[test]
    fn cut_view_spec_defaults() {
        let s = CutViewSpec::default();
        assert_eq!(s.plane.enabled, 0);
        assert!(!s.show_hollow);
        // Pink-ish.
        assert!(s.cap_color[0] > s.cap_color[1]);
        assert!(s.cap_color[0] > s.cap_color[2]);
        for (channel, expected) in s.cap_color[..3].iter().zip([0xE8, 0x4C, 0x4B]) {
            let byte = (channel * 255.0).round() as i32;
            assert!(
                (byte - expected).abs() <= 1,
                "cap colour channel renders as {byte}, not the {expected} its name claims"
            );
        }
    }

    #[test]
    fn orthonormal_basis_is_perpendicular() {
        let n = [0.0, 0.0, 1.0];
        let (u, v) = plane_basis::orthonormal_basis(&n);
        // u and v must be perpendicular to n (dot ~ 0).
        assert!(dot3(&u, &n).abs() < 1e-5);
        assert!(dot3(&v, &n).abs() < 1e-5);
        // u and v must be perpendicular to each other.
        assert!(dot3(&u, &v).abs() < 1e-5);
        // u and v must be unit length.
        assert!((len3(&u) - 1.0).abs() < 1e-5);
        assert!((len3(&v) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn orthonormal_basis_handles_vertical_normal() {
        // normal = +Y (the degenerate helper case) must still produce a valid basis.
        let n = [0.0, 1.0, 0.0];
        let (u, v) = plane_basis::orthonormal_basis(&n);
        assert!(dot3(&u, &n).abs() < 1e-5);
        assert!(dot3(&v, &n).abs() < 1e-5);
    }

    #[test]
    fn cap_quad_produces_4_verts_2_triangles() {
        let plane = ClipPlane::new([0.0, 1.0, 0.0], 0.0);
        let (verts, indices) = cap_quad(&plane, [0.0; 3], 10.0);
        assert_eq!(verts.len(), 4);
        assert_eq!(indices.len(), 6);
        // All verts lie in the Y=0 plane (since normal=+Y, distance=0).
        for v in &verts {
            assert!(v[1].abs() < 1e-5, "vert not in plane: {v:?}");
        }
    }

    fn dot3(a: &[f32; 3], b: &[f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    fn len3(a: &[f32; 3]) -> f32 {
        dot3(a, a).sqrt()
    }
}
