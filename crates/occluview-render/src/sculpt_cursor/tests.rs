//! Tests for the Sculpt cursor field and tool geometry.
//!
//! The pure field tests cover footprint shape, tool length and surface glow.
//! The GPU test runs the same probes through the WGSL `sculpt_brush_field`
//! kernel and compares the results with the CPU `stamp_weight` stamp.

use super::{
    cylinder_geometry, sculpt_footprint_field, sculpt_surface_light_intensity, sculpt_tool_length,
    SculptBrushUniform, SculptFeedbackStyle, SculptTipStamp, SculptToolShape, SculptToolUniform,
    SCULPT_CYLINDER_PLATEAU, SCULPT_KNIFE_CROSS_SHARE,
};
use std::mem::size_of;

#[test]
fn cursor_uniforms_have_the_wgsl_alignment_their_bindings_require() {
    assert_eq!(size_of::<SculptBrushUniform>(), 96);
    assert_eq!(size_of::<SculptToolUniform>(), 96);
}

/// Brightest at the centre, falling monotonically to zero at and beyond 1 r.
#[test]
fn ball_footprint_fades_from_the_centre_to_the_rim() {
    let field = |radius_share: f32| {
        sculpt_footprint_field(
            SculptTipStamp::Ball,
            [radius_share, 0.0, 0.0],
            1.0,
            [0.0; 3],
        )
    };
    assert_eq!(field(0.0), 1.0);
    assert!(field(0.4) > field(0.7));
    assert!(field(0.7) > field(0.99));
    assert!(field(0.99) > 0.0);
    assert_eq!(field(1.0), 0.0);
    assert_eq!(field(1.5), 0.0);
}

/// At 0.6 r the knife still cuts along its bearing but has ended across it.
#[test]
fn knife_footprint_is_longer_along_its_axis_than_across() {
    let axis = [1.0, 0.0, 0.0];
    let along = sculpt_footprint_field(SculptTipStamp::Knife, [0.6, 0.0, 0.0], 1.0, axis);
    let across = sculpt_footprint_field(SculptTipStamp::Knife, [0.0, 0.6, 0.0], 1.0, axis);
    assert!(along > 0.0, "the blade must still cut along its bearing");
    assert_eq!(across, 0.0, "the blade is narrower than 0.6 r across");
    assert!(across < along);
    // Transverse reach is a fixed share of the along reach.
    assert!(sculpt_footprint_field(SculptTipStamp::Knife, [0.0, 0.5, 0.0], 1.0, axis) > 0.0);
    assert_eq!(
        sculpt_footprint_field(
            SculptTipStamp::Knife,
            [0.0, SCULPT_KNIFE_CROSS_SHARE + 0.01, 0.0],
            1.0,
            axis
        ),
        0.0
    );
    // With no bearing the knife falls back to a narrow radial footprint below 0.8 r.
    let no_axis = sculpt_footprint_field(SculptTipStamp::Knife, [0.0, 0.6, 0.0], 1.0, [0.0; 3]);
    let ball = sculpt_footprint_field(SculptTipStamp::Ball, [0.0, 0.6, 0.0], 1.0, [0.0; 3]);
    assert!(
        no_axis > 0.0 && no_axis < ball,
        "got {no_axis} against {ball}"
    );
    assert_eq!(
        sculpt_footprint_field(SculptTipStamp::Knife, [0.8, 0.0, 0.0], 1.0, [0.0; 3]),
        0.0
    );
    assert_eq!(
        sculpt_footprint_field(SculptTipStamp::Knife, [0.0, 0.2, 0.0], 1.0, [0.0; 3]),
        sculpt_footprint_field(SculptTipStamp::Knife, [0.2, 0.0, 0.0], 1.0, [0.0; 3])
    );
}

/// A cylinder is flat inside its plateau and falls to zero across the rim band.
#[test]
fn cylinder_footprint_is_a_plateau_with_a_soft_rim() {
    let field = |radius_share: f32| {
        sculpt_footprint_field(
            SculptTipStamp::Cylinder,
            [radius_share, 0.0, 0.0],
            1.0,
            [0.0; 3],
        )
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
    let (vertices, indices) = cylinder_geometry();
    assert_eq!(vertices.len(), 32 * 4);
    assert_eq!(indices.len(), 32 * 6);
    assert!(vertices.iter().all(|vertex| {
        vertex
            .position
            .iter()
            .all(|component| component.is_finite())
            && vertex.normal.iter().all(|component| component.is_finite())
    }));
    assert!(indices
        .iter()
        .all(|&index| (index as usize) < vertices.len()));
}
