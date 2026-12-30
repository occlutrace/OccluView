use eframe::egui;

use occluview_render::SculptToolShape;

use crate::sculpt::kernel::BrushMode;
use crate::sculpt::tool::{SculptTip, SculptToolKind};

use super::super::cursor_style::{
    sculpt_cursor_action, sculpt_cursor_color, sculpt_cursor_height, sculpt_cursor_linear_rgba,
    sculpt_cursor_look, sculpt_cursor_shape, sculpt_cursor_smooth,
};

#[test]
fn cursor_palette_is_published_to_the_linear_gpu_uniform() {
    let color = sculpt_cursor_linear_rgba(sculpt_cursor_color(BrushMode::Smooth));
    assert!((color[0] - 0.752).abs() < 0.002, "got {}", color[0]);
    assert!((color[1] - 0.813).abs() < 0.002, "got {}", color[1]);
    assert!((color[2] - 0.832).abs() < 0.002, "got {}", color[2]);
    assert!((color[3] - 1.0).abs() < f32::EPSILON);
}

fn channel_order(color: [f32; 3]) -> [usize; 3] {
    let mut indices = [0, 1, 2];
    indices.sort_by(|left, right| color[*left].total_cmp(&color[*right]));
    indices
}

#[test]
fn every_cursor_colour_is_washed_and_still_names_its_mode() {
    for mode in [
        BrushMode::Add,
        BrushMode::Remove,
        BrushMode::Smooth,
        BrushMode::Relax,
    ] {
        let token = egui::Rgba::from(sculpt_cursor_color(mode));
        let raw = [token.r(), token.g(), token.b()];
        let washed = sculpt_cursor_linear_rgba(sculpt_cursor_color(mode));
        for (index, channel) in raw.iter().enumerate() {
            let expected = channel + (1.0 - channel) * 0.75;
            assert!(
                (washed[index] - expected).abs() < 1e-6,
                "the wash is three quarters toward white: {} vs {expected}",
                washed[index]
            );
        }
        // The wash keeps the channel order, so the hue still names the mode.
        assert_eq!(
            channel_order([washed[0], washed[1], washed[2]]),
            channel_order(raw),
            "the wash keeps the mode's channel order"
        );
    }
}

#[test]
#[expect(clippy::float_cmp, reason = "Operation flags are exact values.")]
fn sculpt_cursor_modes_have_distinct_color_and_body_profiles() {
    let add = sculpt_cursor_color(BrushMode::Add);
    let remove = sculpt_cursor_color(BrushMode::Remove);
    let relax = sculpt_cursor_color(BrushMode::Relax);
    let smooth = sculpt_cursor_color(BrushMode::Smooth);
    assert_ne!(add, remove);
    assert_ne!(add, relax);
    assert_ne!(add, smooth);
    assert_ne!(remove, relax);
    assert_ne!(remove, smooth);
    assert_ne!(relax, smooth);

    assert_eq!(sculpt_cursor_action(BrushMode::Add), [0.0, 0.0]);
    assert_eq!(sculpt_cursor_action(BrushMode::Remove), [1.0, 0.0]);
    assert_eq!(sculpt_cursor_action(BrushMode::Relax), [0.0, 1.0]);
    assert_eq!(sculpt_cursor_action(BrushMode::Smooth), [0.0, 0.0]);
    assert_eq!(sculpt_cursor_smooth(BrushMode::Add), 0.0);
    assert_eq!(sculpt_cursor_smooth(BrushMode::Remove), 0.0);
    assert_eq!(sculpt_cursor_smooth(BrushMode::Relax), 0.0);
    assert_eq!(sculpt_cursor_smooth(BrushMode::Smooth), 1.0);
}

#[test]
#[expect(clippy::float_cmp, reason = "Paired cursor heights are exact values.")]
fn sculpt_cursor_heights_order_the_modes() {
    let add_height = sculpt_cursor_height(BrushMode::Add, 0.5, 2.0);
    let remove_height = sculpt_cursor_height(BrushMode::Remove, 0.5, 2.0);
    let relax_height = sculpt_cursor_height(BrushMode::Relax, 0.5, 2.0);
    let smooth_height = sculpt_cursor_height(BrushMode::Smooth, 0.5, 2.0);
    assert_eq!(add_height, remove_height);
    assert_eq!(relax_height, 0.44);
    assert_eq!(smooth_height, 0.89);
    assert_eq!(sculpt_cursor_height(BrushMode::Smooth, 0.0, 1.0), 0.12);
    assert_eq!(sculpt_cursor_height(BrushMode::Smooth, 1.0, 1.0), 0.77);
    assert!(add_height > smooth_height);
    assert!(smooth_height > relax_height);
}

#[test]
fn smooth_colour_is_readable_on_enamel_and_distinct_from_the_other_modes() {
    let smooth = sculpt_cursor_color(BrushMode::Smooth);
    let average = (u16::from(smooth.r()) + u16::from(smooth.g()) + u16::from(smooth.b())) / 3;
    assert!(average < 130, "Smooth cursor is lost on enamel: {smooth:?}");
    for mode in [BrushMode::Add, BrushMode::Remove, BrushMode::Relax] {
        assert_ne!(smooth, sculpt_cursor_color(mode));
    }
}

fn expected_shape(tip: SculptTip) -> SculptToolShape {
    match tip {
        SculptTip::Ball => SculptToolShape::Cone,
        SculptTip::Knife => SculptToolShape::Knife,
        SculptTip::Cylinder => SculptToolShape::Cylinder,
    }
}

#[test]
fn cursor_look_maps_mode_tip_and_shift_before_a_press() {
    for tip in SculptTip::ALL {
        let shape = expected_shape(tip);
        assert_eq!(sculpt_cursor_shape(tip), shape);

        let add = sculpt_cursor_look(SculptToolKind::AddRemove.brush_mode(false, false), tip);
        let remove = sculpt_cursor_look(SculptToolKind::AddRemove.brush_mode(true, false), tip);
        let back = sculpt_cursor_look(SculptToolKind::AddRemove.brush_mode(false, false), tip);
        assert_eq!(add.shape, shape);
        assert_eq!(remove.shape, shape);
        assert_eq!(back.shape, shape);
        assert_ne!(add.color, remove.color);
        assert_ne!(add.action, remove.action);
        assert_eq!(back.color, add.color);
        assert_eq!(back.action, add.action);
        assert_eq!(add.smooth, 0.0);
        assert_eq!(remove.smooth, 0.0);
    }
}

#[test]
fn cursor_look_of_smooth_and_relax_keeps_the_tip() {
    for tip in SculptTip::ALL {
        let shape = expected_shape(tip);
        let smooth = sculpt_cursor_look(SculptToolKind::Smooth.brush_mode(false, false), tip);
        assert_eq!(smooth.shape, shape);
        assert_eq!(smooth.action, [0.0, 0.0]);
        assert_eq!(smooth.smooth, 1.0);
        assert_eq!(smooth.color, sculpt_cursor_color(BrushMode::Smooth));
        assert!(
            sculpt_cursor_height(
                BrushMode::Smooth,
                SculptToolKind::Smooth.dab_strength(0.2, true),
                1.0
            ) > sculpt_cursor_height(BrushMode::Smooth, 0.2, 1.0)
        );

        let relax = sculpt_cursor_look(SculptToolKind::AddRemove.brush_mode(true, true), tip);
        assert_eq!(relax.shape, shape);
        assert_eq!(relax.action, [0.0, 1.0]);
        assert_eq!(relax.smooth, 0.0);
        assert_eq!(relax.color, sculpt_cursor_color(BrushMode::Relax));
    }
}
