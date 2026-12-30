//! Tests for the Sculpt cursor field, strength curve and tool geometry.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "sculpt cursor tests assert uniform bytes and tool profile geometry"
)]

use std::mem::{offset_of, size_of};

use glam::DVec3;
use occluview_geometry::{KNIFE_AXIS_MIN_LENGTH, TipStamp, stamp_weight};

use super::{
    AXIAL_SEGMENTS, SCULPT_CYLINDER_PLATEAU, SCULPT_KNIFE_CROSS_SHARE, SEGMENTS,
    SculptBrushUniform, SculptFeedbackStyle, SculptToolShape, SculptToolUniform, SculptToolVertex,
    sculpt_surface_light_intensity, sculpt_tool_length, tool_vertex_layout, unit_tube_geometry,
};

mod gpu;

/// CPU counterpart of the WGSL `sculpt_brush_field`; 0 for a non-positive or non-finite radius.
#[must_use]
fn sculpt_footprint_field(tip: TipStamp, offset: [f32; 3], radius: f32, axis: [f32; 3]) -> f32 {
    if !radius.is_finite() || radius <= 0.0 {
        return 0.0;
    }
    let offset = DVec3::new(
        f64::from(offset[0]),
        f64::from(offset[1]),
        f64::from(offset[2]),
    );
    let axis = DVec3::new(f64::from(axis[0]), f64::from(axis[1]), f64::from(axis[2]));
    let axis = (axis.is_finite() && axis.length() > KNIFE_AXIS_MIN_LENGTH).then_some(axis);
    stamp_weight(tip, offset, offset.length(), axis, f64::from(radius)) as f32
}

fn shader_struct_layout(source: &str, name: &str) -> (Vec<usize>, usize) {
    let module = naga::front::wgsl::parse_str(source).expect("shader parses");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("shader validates");
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some(name))
        .expect("shader declares the uniform struct");
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("{name} is a WGSL struct");
    };
    (
        members
            .iter()
            .map(|member| usize::try_from(member.offset).expect("member offset fits usize"))
            .collect(),
        usize::try_from(*span).expect("struct span fits usize"),
    )
}

#[test]
fn cursor_uniforms_have_the_wgsl_alignment_their_bindings_require() {
    assert_eq!(size_of::<SculptBrushUniform>(), 96);
    assert_eq!(size_of::<SculptToolUniform>(), 112);
}

/// Brightest at the center, zero at and beyond 1 r.
#[test]
fn ball_footprint_fades_from_the_centre_to_the_rim() {
    let field = |radius_share: f32| {
        sculpt_footprint_field(TipStamp::Ball, [radius_share, 0.0, 0.0], 1.0, [0.0; 3])
    };
    assert_eq!(field(0.0), 1.0);
    assert!(field(0.4) > field(0.7));
    assert!(field(0.7) > field(0.99));
    assert!(field(0.99) > 0.0);
    assert_eq!(field(1.0), 0.0);
    assert_eq!(field(1.5), 0.0);
}

#[test]
fn footprint_field_is_zero_for_non_finite_input_or_non_positive_radius() {
    let tips = [TipStamp::Ball, TipStamp::Knife, TipStamp::Cylinder];
    for tip in tips {
        for radius in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(
                sculpt_footprint_field(tip, [0.0, 0.0, 0.0], radius, [1.0, 0.0, 0.0]),
                0.0,
                "{tip:?} radius {radius}"
            );
        }
        for offset in [[f32::NAN, 0.0, 0.0], [f32::INFINITY, 0.0, 0.0]] {
            assert_eq!(
                sculpt_footprint_field(tip, offset, 1.0, [1.0, 0.0, 0.0]),
                0.0,
                "{tip:?} offset {offset:?}"
            );
        }
    }
}

#[test]
fn knife_footprint_is_longer_along_its_axis_than_across() {
    let axis = [1.0, 0.0, 0.0];
    let along = sculpt_footprint_field(TipStamp::Knife, [0.6, 0.0, 0.0], 1.0, axis);
    let across = sculpt_footprint_field(TipStamp::Knife, [0.0, 0.6, 0.0], 1.0, axis);
    assert!(along > 0.0, "the blade must still cut along its bearing");
    assert_eq!(across, 0.0, "the blade is narrower than 0.6 r across");
    assert!(across < along);
    assert!(sculpt_footprint_field(TipStamp::Knife, [0.0, 0.5, 0.0], 1.0, axis) > 0.0);
    assert_eq!(
        sculpt_footprint_field(
            TipStamp::Knife,
            [0.0, SCULPT_KNIFE_CROSS_SHARE + 0.01, 0.0],
            1.0,
            axis
        ),
        0.0
    );
    let no_axis = sculpt_footprint_field(TipStamp::Knife, [0.0, 0.6, 0.0], 1.0, [0.0; 3]);
    let ball = sculpt_footprint_field(TipStamp::Ball, [0.0, 0.6, 0.0], 1.0, [0.0; 3]);
    assert!(
        no_axis > 0.0 && no_axis < ball,
        "got {no_axis} against {ball}"
    );
    assert_eq!(
        sculpt_footprint_field(TipStamp::Knife, [0.8, 0.0, 0.0], 1.0, [0.0; 3]),
        0.0
    );
    assert_eq!(
        sculpt_footprint_field(TipStamp::Knife, [0.0, 0.2, 0.0], 1.0, [0.0; 3]),
        sculpt_footprint_field(TipStamp::Knife, [0.2, 0.0, 0.0], 1.0, [0.0; 3])
    );
}

#[test]
fn cylinder_footprint_is_a_plateau_with_a_soft_rim() {
    let field = |radius_share: f32| {
        sculpt_footprint_field(TipStamp::Cylinder, [radius_share, 0.0, 0.0], 1.0, [0.0; 3])
    };
    assert_eq!(field(0.0), 1.0);
    assert_eq!(field(SCULPT_CYLINDER_PLATEAU * 0.5), 1.0);
    assert_eq!(field(SCULPT_CYLINDER_PLATEAU), 1.0);
    let rim = field(SCULPT_CYLINDER_PLATEAU + (1.0 - SCULPT_CYLINDER_PLATEAU) * 0.5);
    assert!(rim > 0.0 && rim < 1.0, "the rim must blend, got {rim}");
    assert_eq!(field(1.0), 0.0);
}

#[test]
fn tool_height_is_finite_and_bounded() {
    assert_eq!(sculpt_tool_length(f32::NEG_INFINITY), 0.65);
    assert_eq!(sculpt_tool_length(f32::NAN), 0.65);
    assert_eq!(sculpt_tool_length(0.0), 0.65);
    assert_eq!(sculpt_tool_length(1.0), 2.6);
    assert_eq!(sculpt_tool_length(f32::INFINITY), 2.6);
    assert!(sculpt_tool_length(0.5) > 0.65);
    assert!(sculpt_tool_length(0.5) < 2.6);
}

#[test]
fn surface_glow_is_monotonic_without_a_zero_strength_blackout() {
    let weak = sculpt_surface_light_intensity(0.0);
    let medium = sculpt_surface_light_intensity(0.5);
    let strong = sculpt_surface_light_intensity(1.0);

    assert!(weak > 0.0);
    assert!(weak < medium);
    assert!(medium < strong);
    assert!(sculpt_surface_light_intensity(f32::INFINITY).is_finite());
}

#[test]
fn tool_shapes_have_stable_gpu_tags() {
    assert_eq!(SculptToolShape::Cone as u32, 0);
    assert_eq!(SculptToolShape::Cylinder as u32, 1);
    assert_eq!(SculptToolShape::Knife as u32, 2);
}

#[test]
fn cursor_feedback_styles_have_stable_gpu_tags() {
    assert_eq!(SculptFeedbackStyle::Solid as u32, 0);
    assert_eq!(SculptFeedbackStyle::Dashed as u32, 1);
}

#[test]
fn tool_geometry_is_open_and_uses_bounded_static_buffers() {
    let (vertices, indices) = unit_tube_geometry();
    assert_eq!(vertices.len(), (SEGMENTS + 1) * (AXIAL_SEGMENTS + 1));
    assert_eq!(indices.len(), SEGMENTS * AXIAL_SEGMENTS * 6);
    assert!(vertices.iter().all(|vertex| {
        vertex
            .position
            .iter()
            .all(|component| component.is_finite())
            && vertex.normal.iter().all(|component| component.is_finite())
    }));
    assert!(
        indices
            .iter()
            .all(|&index| (index as usize) < vertices.len())
    );
    for vertex in &vertices {
        let radius = vertex.position[0].hypot(vertex.position[1]);
        assert!(
            (radius - 1.0).abs() < 1e-6,
            "vertex outside the unit ring: {vertex:?}"
        );
        assert!(
            (0.0..=1.0).contains(&vertex.position[2]),
            "vertex outside the open axial span: {vertex:?}"
        );
    }
    for level in 0..=AXIAL_SEGMENTS {
        let z = level as f32 / AXIAL_SEGMENTS as f32;
        assert_eq!(
            vertices
                .iter()
                .filter(|v| (v.position[2] - z).abs() < 1e-6)
                .count(),
            SEGMENTS + 1,
            "missing ring at axial level {level}"
        );
    }
}

#[test]
fn tool_vertex_layout_matches_the_vertex_struct() {
    let layout = tool_vertex_layout();
    assert_eq!(layout.array_stride, size_of::<SculptToolVertex>() as u64);
    assert_eq!(layout.step_mode, wgpu::VertexStepMode::Vertex);
    assert_eq!(layout.attributes.len(), 2);
    assert_eq!(
        layout.attributes[0].offset,
        offset_of!(SculptToolVertex, position) as u64
    );
    assert_eq!(layout.attributes[0].format, wgpu::VertexFormat::Float32x3);
    assert_eq!(layout.attributes[0].shader_location, 0);
    assert_eq!(
        layout.attributes[1].offset,
        offset_of!(SculptToolVertex, normal) as u64
    );
    assert_eq!(layout.attributes[1].format, wgpu::VertexFormat::Float32x3);
    assert_eq!(layout.attributes[1].shader_location, 1);
}

#[test]
fn sculpt_uniform_offsets_match_the_wgsl_structs() {
    let (brush_offsets, brush_span) = shader_struct_layout(
        crate::sculpt_cursor::SCULPT_FEEDBACK_SHADER_SRC,
        "SculptBrushUniform",
    );
    assert_eq!(
        brush_offsets,
        [
            offset_of!(SculptBrushUniform, center),
            offset_of!(SculptBrushUniform, radius),
            offset_of!(SculptBrushUniform, normal),
            offset_of!(SculptBrushUniform, intensity),
            offset_of!(SculptBrushUniform, axis),
            offset_of!(SculptBrushUniform, tip),
            offset_of!(SculptBrushUniform, color),
            offset_of!(SculptBrushUniform, visible),
            offset_of!(SculptBrushUniform, knife_cross_share),
            offset_of!(SculptBrushUniform, cylinder_plateau),
            offset_of!(SculptBrushUniform, knife_axis_min_length),
            offset_of!(SculptBrushUniform, edge_style),
            offset_of!(SculptBrushUniform, padding_0),
            offset_of!(SculptBrushUniform, padding_1),
            offset_of!(SculptBrushUniform, padding_2),
        ],
        "SculptBrushUniform member offsets"
    );
    assert_eq!(brush_span, size_of::<SculptBrushUniform>());

    let (tool_offsets, tool_span) = shader_struct_layout(
        include_str!("../../shaders/sculpt_tool.wgsl"),
        "SculptToolUniform",
    );
    assert_eq!(
        tool_offsets,
        [
            offset_of!(SculptToolUniform, model),
            offset_of!(SculptToolUniform, color),
            offset_of!(SculptToolUniform, opacity),
            offset_of!(SculptToolUniform, shape),
            offset_of!(SculptToolUniform, action),
            offset_of!(SculptToolUniform, smooth),
            offset_of!(SculptToolUniform, knife_cross_share),
            offset_of!(SculptToolUniform, cylinder_plateau),
            offset_of!(SculptToolUniform, padding_0),
        ],
        "SculptToolUniform member offsets"
    );
    assert_eq!(tool_span, size_of::<SculptToolUniform>());
}
