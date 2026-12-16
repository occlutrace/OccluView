//! Shader-layout and identity tests for the mesh uniform and contact stops.

#![allow(
    clippy::expect_used,
    reason = "uniform tests assert shader-facing field values with explicit expectations"
)]

use std::mem::offset_of;

use occluview_contact::MAX_CONTACT_STOPS;

use super::*;

fn parse_shader(source: &str) -> naga::Module {
    let module = naga::front::wgsl::parse_str(source).expect("renderer WGSL parses");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("renderer WGSL validates");
    module
}

fn scalar_name(scalar: naga::Scalar) -> &'static str {
    match (scalar.kind, scalar.width) {
        (naga::ScalarKind::Float, 4) => "f32",
        (naga::ScalarKind::Uint, 4) => "u32",
        (naga::ScalarKind::Sint, 4) => "i32",
        _ => "unsupported scalar",
    }
}

fn shader_type_name(module: &naga::Module, ty: naga::Handle<naga::Type>) -> String {
    match &module.types[ty].inner {
        naga::TypeInner::Scalar(scalar) => scalar_name(*scalar).to_owned(),
        naga::TypeInner::Vector { size, scalar } => {
            format!("vec{}<{}>", u8::from(*size), scalar_name(*scalar))
        }
        naga::TypeInner::Matrix {
            columns,
            rows,
            scalar,
        } => format!(
            "mat{}x{}<{}>",
            u8::from(*columns),
            u8::from(*rows),
            scalar_name(*scalar)
        ),
        naga::TypeInner::Array { base, size, .. } => {
            let count = match *size {
                naga::ArraySize::Constant(count) => count.get().to_string(),
                naga::ArraySize::Pending(_) => "override".to_owned(),
                naga::ArraySize::Dynamic => "dynamic".to_owned(),
            };
            format!("array<{}, {count}>", shader_type_name(module, *base))
        }
        _ => "unsupported WGSL type".to_owned(),
    }
}

#[allow(
    clippy::panic,
    reason = "the test asserts a shader capacity invariant by panic"
)]
fn struct_fields(module: &naga::Module, name: &str) -> Vec<(String, usize, String)> {
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some(name))
        .expect("shader declares the requested uniform struct");
    let naga::TypeInner::Struct { members, .. } = &ty.inner else {
        panic!("the uniform type is a WGSL struct");
    };
    members
        .iter()
        .map(|member| {
            (
                member
                    .name
                    .clone()
                    .expect("uniform struct members are named"),
                usize::try_from(member.offset).expect("WGSL struct offset fits usize"),
                shader_type_name(module, member.ty),
            )
        })
        .collect()
}

#[test]
fn mesh_uniform_shader_layout_matches_the_host_buffer() {
    let shader = parse_shader(include_str!("../../shaders/mesh.wgsl"));
    let actual = struct_fields(&shader, "MeshUniform");
    let expected = compute_mesh_uniform_expected_fields();

    assert_eq!(actual.len(), expected.len());
    for ((name, offset, ty), (expected_name, expected_offset, expected_ty)) in
        actual.iter().zip(expected)
    {
        assert_eq!(name, expected_name);
        assert_eq!(*offset, expected_offset);
        assert_eq!(ty, expected_ty);
    }
    assert_eq!(size_of::<GpuMeshUniform>(), 400);
}

fn compute_mesh_uniform_expected_fields() -> [(&'static str, usize, &'static str); 16] {
    [
        ("model", offset_of!(GpuMeshUniform, model), "mat4x4<f32>"),
        ("tint", offset_of!(GpuMeshUniform, tint), "vec4<f32>"),
        ("opacity", offset_of!(GpuMeshUniform, opacity), "f32"),
        (
            "has_texture",
            offset_of!(GpuMeshUniform, has_texture),
            "u32",
        ),
        (
            "show_orientation",
            offset_of!(GpuMeshUniform, show_orientation),
            "u32",
        ),
        (
            "show_vertex_colors",
            offset_of!(GpuMeshUniform, show_vertex_colors),
            "u32",
        ),
        (
            "show_texture",
            offset_of!(GpuMeshUniform, show_texture),
            "u32",
        ),
        (
            "measured_map",
            offset_of!(GpuMeshUniform, measured_map),
            "u32",
        ),
        (
            "contact_map",
            offset_of!(GpuMeshUniform, contact_map),
            "u32",
        ),
        (
            "contact_field_width",
            offset_of!(GpuMeshUniform, contact_field_width),
            "f32",
        ),
        (
            "contact_gap",
            offset_of!(GpuMeshUniform, contact_gap),
            "vec4<f32>",
        ),
        (
            "contact_stops",
            offset_of!(GpuMeshUniform, contact_stops),
            "array<vec4<f32>, 16>",
        ),
        (
            "contact_stop_count",
            offset_of!(GpuMeshUniform, contact_stop_count),
            "u32",
        ),
        (
            "overlay_paint",
            offset_of!(GpuMeshUniform, overlay_paint),
            "u32",
        ),
        (
            "contact_padding_0",
            offset_of!(GpuMeshUniform, contact_padding),
            "u32",
        ),
        (
            "contact_padding_1",
            offset_of!(GpuMeshUniform, contact_padding) + size_of::<u32>(),
            "u32",
        ),
    ]
}

#[test]
fn sculpt_feedback_reads_the_same_uniform_prefix() {
    let shader = parse_shader(crate::sculpt_cursor::SCULPT_FEEDBACK_SHADER_SRC);
    let fields = struct_fields(&shader, "MeshUniform");
    let host_model_offset = offset_of!(GpuMeshUniform, model);
    let host_tint_offset = offset_of!(GpuMeshUniform, tint);
    let host_opacity_offset = offset_of!(GpuMeshUniform, opacity);

    assert_eq!(fields.first().map(|field| field.0.as_str()), Some("model"));
    for (name, offset, ty) in [
        ("model", host_model_offset, "mat4x4<f32>"),
        ("tint", host_tint_offset, "vec4<f32>"),
        ("opacity", host_opacity_offset, "f32"),
    ] {
        assert!(
            fields
                .iter()
                .any(|field| { field.0 == name && field.1 == offset && field.2 == ty })
        );
    }
}

#[test]
fn identity_is_400_bytes_and_aligned() {
    assert_eq!(size_of::<GpuMeshUniform>(), 400);
    // WGSL rounds a uniform struct's size up to a 16-byte multiple; Rust aligns
    // this struct to 4.
    assert_eq!(size_of::<GpuMeshUniform>() % 16, 0);
    assert_eq!(align_of::<GpuMeshUniform>(), 4);
}

#[test]
fn identity_round_trips() {
    let u = GpuMeshUniform::identity();
    assert_eq!(u.tint, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(u.opacity, 1.0);
    assert_eq!(u.has_texture, 0);
    assert_eq!(u.model[0], 1.0);
    assert_eq!(u.model[5], 1.0);
    assert_eq!(u.model[10], 1.0);
    assert_eq!(u.model[15], 1.0);
    assert_eq!(u.model[1], 0.0);
}

/// Inert values keep the shader arithmetic defined when no table is bound.
#[test]
fn an_identity_uniform_binds_no_contact_field() {
    let u = GpuMeshUniform::identity();
    assert_eq!(u.contact_map, 0);
    assert_eq!(u.contact_field_width, 1.0);
    assert_eq!(u.contact_stop_count, 1);
    assert_eq!(u.contact_gap, [0.0; 4]);
}

#[test]
fn a_ramp_wider_than_the_table_keeps_the_stops_that_fit() {
    let mut u = GpuMeshUniform::identity();
    let stops: Vec<[f32; 4]> = (0..20)
        .map(|i| {
            let mm = -(i as f32);
            [mm, 0.5, 0.0, 0.0]
        })
        .collect();

    let copied = u.set_contact_paint(64, 0.01, 0.01, &stops);

    assert_eq!(copied, CONTACT_STOP_CAPACITY);
    assert_eq!(u.contact_map, 1);
    assert_eq!(u.contact_stop_count, CONTACT_STOP_CAPACITY as u32);
    assert_eq!(u.contact_field_width, 64.0);
    assert_eq!(u.contact_gap, [0.01, 0.01, 0.0, 0.0]);
    assert_eq!(u.contact_stops[0], [0.0, 0.5, 0.0, 0.0]);
    assert_eq!(u.contact_stops[15][0], -15.0);
}

/// The renderer stop table must hold every stop the contact law can produce.
#[test]
fn the_contact_stop_capacity_matches_the_contact_stop_table() {
    assert_eq!(CONTACT_STOP_CAPACITY, MAX_CONTACT_STOPS);
}

#[test]
fn an_empty_ramp_is_refused() {
    let mut u = GpuMeshUniform::identity();
    assert_eq!(u.set_contact_paint(64, 0.01, 0.01, &[]), 0);
    assert_eq!(u.contact_map, 0);
    assert_eq!(
        u.set_contact_paint(0, 0.01, 0.01, &[[0.0, 1.0, 0.0, 0.0]]),
        0
    );
    assert_eq!(u.contact_map, 0);
}

#[test]
fn an_invalid_contact_update_clears_previous_paint() {
    let stops = [[0.0, 1.0, 0.0, 0.0]];
    for (width, ramp) in [(64, &[][..]), (0, &stops[..])] {
        let mut uniform = GpuMeshUniform::identity();
        assert_eq!(uniform.set_contact_paint(64, 0.01, 0.01, &stops), 1);
        assert_eq!(uniform.contact_map, 1);
        assert_eq!(uniform.set_contact_paint(width, 0.01, 0.01, ramp), 0);
        assert_eq!(uniform.contact_map, 0);
    }
}

/// Non-finite stops and edges are zeroed before they reach the shader.
#[test]
fn a_non_finite_stop_or_gap_edge_is_replaced_not_stored() {
    let mut u = GpuMeshUniform::identity();
    u.set_contact_paint(
        8,
        f32::NAN,
        f32::INFINITY,
        &[[-0.1, f32::NAN, f32::INFINITY, 0.2]],
    );

    assert_eq!(u.contact_gap, [0.0, 0.0, 0.0, 0.0]);
    assert_eq!(u.contact_stops[0], [-0.1, 0.0, 0.0, 0.2]);
}

/// A negative feather width is stored as zero, not as an inverted ramp.
#[test]
fn a_negative_feather_width_becomes_zero() {
    let mut u = GpuMeshUniform::identity();
    u.set_contact_paint(8, 0.5, -0.2, &[[0.0, 0.5, 0.0, 0.0]]);

    assert_eq!(u.contact_gap, [0.5, 0.0, 0.0, 0.0]);
}

#[test]
fn clearing_the_paint_keeps_the_ramp() {
    let mut u = GpuMeshUniform::identity();
    u.set_contact_paint(16, 0.02, 0.02, &[[0.0, 0.5, 0.0, 0.0]]);
    u.clear_contact_paint();

    assert_eq!(u.contact_map, 0);
    assert_eq!(u.contact_stop_count, 1);
    assert_eq!(u.contact_stops[0], [0.0, 0.5, 0.0, 0.0]);
}

/// The shader copies this constant by hand, so pin it to the core tint.
#[test]
fn neutral_material_matches_the_core_untextured_tint() {
    const NEUTRAL_MATERIAL_RGB: [f32; 3] = [0.82, 0.68, 0.42];
    let [r, g, b, _a] = occluview_core::DEFAULT_UNTEXTURED_MESH_TINT;
    assert_eq!(NEUTRAL_MATERIAL_RGB, [r, g, b]);
    let shader = include_str!("../../shaders/mesh.wgsl");
    let expected = format!(
        "const NEUTRAL_MATERIAL_RGB: vec3<f32> = vec3<f32>({:.2}, {:.2}, {:.2});",
        NEUTRAL_MATERIAL_RGB[0], NEUTRAL_MATERIAL_RGB[1], NEUTRAL_MATERIAL_RGB[2]
    );
    assert!(
        shader.contains(&expected),
        "mesh.wgsl NEUTRAL_MATERIAL_RGB must match the core tint"
    );
}
