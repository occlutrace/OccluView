use super::cursor_style::{
    sculpt_cursor_action, sculpt_cursor_color, sculpt_cursor_height, sculpt_cursor_linear_rgba,
};
use crate::sculpt::sculpt_kernel::BrushMode;
use eframe::egui;

#[test]
fn cursor_palette_is_published_to_the_linear_gpu_uniform() {
    let color = sculpt_cursor_linear_rgba(sculpt_cursor_color(BrushMode::Smooth));
    assert!((color[0] - 0.761).abs() < 0.002, "got {}", color[0]);
    assert!((color[1] - 0.764).abs() < 0.002, "got {}", color[1]);
    assert!((color[2] - 0.766).abs() < 0.002, "got {}", color[2]);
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
            assert!(
                washed[index] > 0.7,
                "a washed channel must stay pale, got {}",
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
#[allow(
    clippy::float_cmp,
    reason = "Operation flags and paired cursor heights are exact values."
)]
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
    assert_eq!(sculpt_cursor_action(BrushMode::Smooth), [0.0, 1.0]);
    let add_height = sculpt_cursor_height(BrushMode::Add, 0.5, 2.0);
    let remove_height = sculpt_cursor_height(BrushMode::Remove, 0.5, 2.0);
    let relax_height = sculpt_cursor_height(BrushMode::Relax, 0.5, 2.0);
    let smooth_height = sculpt_cursor_height(BrushMode::Smooth, 0.5, 2.0);
    assert_eq!(add_height, remove_height);
    assert_eq!(relax_height, smooth_height);
    assert!(add_height > relax_height);
}
