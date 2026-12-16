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
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::panic,
        reason = "clipping tests construct planes and assert their geometry"
    )]

    use core::mem::offset_of;

    use super::*;

    #[test]
    fn clip_plane_disabled_is_identity() {
        let c = ClipPlane::disabled();
        assert_eq!(c.enabled, 0);
        assert_eq!(c.normal, [0.0, 0.0, 1.0]);
        assert_eq!(c.distance, 0.0);
        assert_eq!(c.pad, [0, 0, 0]);
    }

    #[test]
    fn clip_plane_normalizes() {
        let c = ClipPlane::new([0.0, 0.0, 5.0], 0.0);
        assert_eq!(c.normal, [0.0, 0.0, 1.0]);
        assert_eq!(c.enabled, 1);
    }

    #[test]
    fn clip_plane_normalizes_normals_whose_squared_length_overflows() {
        assert_eq!(
            ClipPlane::new([f32::MAX, 0.0, 0.0], 0.0).normal,
            [1.0, 0.0, 0.0]
        );
        let large = ClipPlane::new([f32::MAX, f32::MAX, f32::MAX], 0.0);
        let len = (large.normal[0] * large.normal[0]
            + large.normal[1] * large.normal[1]
            + large.normal[2] * large.normal[2])
            .sqrt();
        assert!(
            (len - 1.0).abs() < 1e-5,
            "large normal normalized to {large:?}"
        );
        let infinite = ClipPlane::new([f32::INFINITY, 0.0, 0.0], 0.0);
        assert_eq!(infinite.normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn clip_plane_zero_normal_falls_back_to_z() {
        let c = ClipPlane::new([0.0, 0.0, 0.0], 1.0);
        assert_eq!(c.normal, [0.0, 0.0, 1.0]);
        assert_eq!(c.distance, 1.0);
    }

    #[test]
    fn clip_plane_non_finite_distance_falls_back_to_zero() {
        for distance in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(ClipPlane::new([0.0, 0.0, 1.0], distance).distance, 0.0);
        }
    }

    #[test]
    fn clip_plane_is_32_bytes_std140() {
        assert_eq!(size_of::<ClipPlane>(), 32);
    }

    #[test]
    fn clip_plane_layout_matches_every_shader() {
        let sources = [
            ("mesh", include_str!("../shaders/mesh.wgsl")),
            ("sculpt_tool", include_str!("../shaders/sculpt_tool.wgsl")),
            (
                "sculpt_feedback",
                crate::sculpt_cursor::SCULPT_FEEDBACK_SHADER_SRC,
            ),
        ];
        for (name, source) in sources {
            let module = naga::front::wgsl::parse_str(source).expect("clip shader parses");
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .expect("clip shader validates");
            let (_, ty) = module
                .types
                .iter()
                .find(|(_, ty)| ty.name.as_deref() == Some("ClipPlane"))
                .expect("shader declares the ClipPlane struct");
            let naga::TypeInner::Struct { members, span } = &ty.inner else {
                panic!("ClipPlane is a struct");
            };
            let offsets = members
                .iter()
                .map(|member| {
                    usize::try_from(member.offset).expect("ClipPlane member offset fits usize")
                })
                .collect::<Vec<_>>();
            assert_eq!(
                offsets,
                [
                    offset_of!(ClipPlane, normal),
                    offset_of!(ClipPlane, distance),
                    offset_of!(ClipPlane, enabled),
                    offset_of!(ClipPlane, pad),
                ],
                "{name} ClipPlane member offsets"
            );
            assert_eq!(
                usize::try_from(*span).expect("ClipPlane span fits usize"),
                size_of::<ClipPlane>(),
                "{name} ClipPlane size"
            );
        }
    }

    #[test]
    fn cut_view_spec_defaults() {
        let s = CutViewSpec::default();
        assert_eq!(s.plane.enabled, 0);
        assert!(!s.show_hollow);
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
        assert!(dot3(&u, &n).abs() < 1e-5);
        assert!(dot3(&v, &n).abs() < 1e-5);
        assert!(dot3(&u, &v).abs() < 1e-5);
        assert!((len3(&u) - 1.0).abs() < 1e-5);
        assert!((len3(&v) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn orthonormal_basis_handles_vertical_normal() {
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
        for v in &verts {
            assert!(v[1].abs() < 1e-5, "vert not in plane: {v:?}");
        }
    }

    #[test]
    fn cap_quad_lands_on_a_plane_offset_along_its_normal() {
        let plane = ClipPlane::new([0.0, 0.0, 1.0], 5.0);
        let (verts, _indices) = cap_quad(&plane, [0.0; 3], 1.0);

        for v in &verts {
            assert!(
                (v[2] - 5.0).abs() < 1e-5,
                "vert not on the z = 5 plane: {v:?}"
            );
        }
    }

    #[test]
    fn cap_quad_is_centered_on_the_plane_projection_of_center() {
        let plane = ClipPlane::new([0.0, 0.0, 1.0], 2.0);
        let (verts, _indices) = cap_quad(&plane, [1.0, 2.0, 5.0], 3.0);
        let center = [
            verts.iter().map(|v| v[0]).sum::<f32>() / 4.0,
            verts.iter().map(|v| v[1]).sum::<f32>() / 4.0,
            verts.iter().map(|v| v[2]).sum::<f32>() / 4.0,
        ];
        for (got, expected) in center.iter().zip([1.0_f32, 2.0, 2.0]) {
            assert!((got - expected).abs() < 1e-5, "cap center {center:?}");
        }
        let corner = (3.0_f32 * 3.0 + 3.0_f32 * 3.0).sqrt();
        for v in &verts {
            let d = ((v[0] - center[0]).powi(2)
                + (v[1] - center[1]).powi(2)
                + (v[2] - center[2]).powi(2))
            .sqrt();
            assert!(
                (d - corner).abs() < 1e-5,
                "corner distance {d}, want {corner}"
            );
        }
    }

    fn dot3(a: &[f32; 3], b: &[f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    fn len3(a: &[f32; 3]) -> f32 {
        dot3(a, a).sqrt()
    }
}
