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
        ("mesh", include_str!("../../shaders/mesh.wgsl")),
        (
            "sculpt_tool",
            include_str!("../../shaders/sculpt_tool.wgsl"),
        ),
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
        let d =
            ((v[0] - center[0]).powi(2) + (v[1] - center[1]).powi(2) + (v[2] - center[2]).powi(2))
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
