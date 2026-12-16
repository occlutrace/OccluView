//! Tests for drag translation constraints and turn-follow rotation geometry.

use super::*;

fn front_view() -> TurnFrame {
    TurnFrame {
        toward_viewer: Vec3::Z,
        camera_right: Vec3::X,
        camera_up: Vec3::Y,
        centre: Vec3::ZERO,
        radius: 20.0,
    }
}

#[test]
fn a_degenerate_viewport_never_produces_an_infinity() {
    for (camera_mm, viewport_px) in [
        (0.0, 0.0),
        (0.0, 800.0),
        (40.0, 0.0),
        (f32::EPSILON, 0.5),
        (1e9, 1.0),
    ] {
        let scale = mm_per_pixel(camera_mm, viewport_px);
        assert!(
            scale.is_finite() && scale > 0.0,
            "{camera_mm} mm over {viewport_px} px gave {scale}"
        );
    }
}

#[test]
fn a_pixel_spans_the_camera_height_over_the_viewport_height() {
    assert!((mm_per_pixel(40.0, 800.0) - 0.05).abs() < f32::EPSILON);
    assert!(
        mm_per_pixel(40.0, 400.0) > mm_per_pixel(40.0, 800.0),
        "a shorter viewport puts more millimetres in a pixel"
    );
}

fn tilted_view() -> (Vec3, Vec3, Vec3) {
    let (sin, cos) = 0.6_f32.sin_cos();
    (Vec3::X, Vec3::new(0.0, cos, -sin), Vec3::new(0.0, sin, cos))
}

/// What the view shows of a world motion: its part in the view plane.
fn shown(motion: Vec3, toward_viewer: Vec3) -> Vec3 {
    motion - toward_viewer * motion.dot(toward_viewer)
}

#[test]
fn free_movement_passes_the_delta_through() {
    let delta = Vec3::new(1.0, -2.0, 3.0);
    assert_eq!(
        constrain_translation(delta, DragConstraint::Free, Vec3::Z),
        delta
    );
}

#[test]
fn a_plane_constrained_drag_keeps_the_scan_under_the_cursor() {
    let (right, up, toward) = tilted_view();
    for (across, along) in [(1.0, 0.0), (0.0, 1.0), (-0.7, 0.4)] {
        let delta = right * across + up * along;
        let moved = constrain_translation(delta, DragConstraint::XyPlane, toward);
        assert!(moved.z.abs() < 1e-6, "{moved:?} left the plane");
        assert!(
            (shown(moved, toward) - delta).length() < 1e-5,
            "the cursor went {delta:?} and the scan was seen to go {:?}",
            shown(moved, toward)
        );
    }
    let square_on =
        constrain_translation(Vec3::new(1.0, -2.0, 0.0), DragConstraint::XyPlane, Vec3::Z);
    assert_eq!(square_on, Vec3::new(1.0, -2.0, 0.0));
}

#[test]
fn an_axis_constrained_drag_keeps_pace_with_the_cursor() {
    let (right, up, toward) = tilted_view();
    let axis_on_screen = shown(Vec3::Z, toward).normalize();
    for (across, along) in [(0.0, 1.0), (0.0, -0.3), (0.8, 0.5)] {
        let delta = right * across + up * along;
        let moved = constrain_translation(delta, DragConstraint::ZOnly, toward);
        assert_eq!((moved.x, moved.y), (0.0, 0.0), "{moved:?} left the axis");
        assert!(
            (shown(moved, toward).dot(axis_on_screen) - delta.dot(axis_on_screen)).abs() < 1e-5,
            "the cursor went {delta:?} and the scan moved {moved:?}"
        );
    }
    let front = constrain_translation(Vec3::new(1.0, 0.0, 3.0), DragConstraint::ZOnly, -Vec3::Y);
    assert_eq!(front, Vec3::new(0.0, 0.0, 3.0));
}

#[test]
fn a_constraint_seen_end_on_does_not_move_the_scan_in_depth() {
    assert_eq!(
        constrain_translation(Vec3::new(2.0, 3.0, 0.0), DragConstraint::ZOnly, Vec3::Z),
        Vec3::ZERO
    );
    assert_eq!(
        constrain_translation(Vec3::new(1.0, 0.0, 3.0), DragConstraint::XyPlane, -Vec3::Y),
        Vec3::new(1.0, 0.0, 0.0)
    );
}

#[test]
fn a_screen_drag_moves_the_scan_the_way_the_pointer_went() {
    let world = screen_delta_to_world(egui::vec2(10.0, 4.0), Vec3::X, Vec3::Y, 0.1);
    assert!((world.x - 1.0).abs() < 1e-6, "{world:?}");
    assert!((world.y + 0.4).abs() < 1e-6, "{world:?}");
}

#[test]
fn a_zero_or_broken_scale_moves_nothing() {
    assert_eq!(
        screen_delta_to_world(egui::vec2(50.0, 50.0), Vec3::X, Vec3::Y, 0.0),
        Vec3::ZERO
    );
    assert_eq!(
        screen_delta_to_world(egui::vec2(50.0, 50.0), Vec3::X, Vec3::Y, f32::NAN),
        Vec3::ZERO
    );
}

#[test]
fn invalid_or_overflowing_translation_input_cannot_poison_a_layer_pose() {
    for (motion, right, up, scale) in [
        (egui::vec2(f32::NAN, 0.0), Vec3::X, Vec3::Y, 0.1),
        (egui::vec2(0.0, f32::INFINITY), Vec3::X, Vec3::Y, 0.1),
        (egui::vec2(1.0, 0.0), Vec3::splat(f32::NAN), Vec3::Y, 0.1),
        (
            egui::vec2(0.0, 1.0),
            Vec3::X,
            Vec3::splat(f32::INFINITY),
            0.1,
        ),
        (egui::vec2(f32::MAX, 0.0), Vec3::X, Vec3::Y, 2.0),
    ] {
        let delta = screen_delta_to_world(motion, right, up, scale);
        assert_eq!(
            delta,
            Vec3::ZERO,
            "unusable motion must leave the scan still"
        );
        let pose = Affine3A::from_translation(Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(Affine3A::from_translation(delta) * pose, pose);
    }
}

#[test]
fn an_empty_drag_produces_no_rotation() {
    let turn = turn_following_grab(Vec3::new(3.0, 4.0, 12.0), Vec3::ZERO, front_view());
    assert!(turn.to_axis_angle().1.abs() < 1e-6);
}

#[test]
fn the_ball_is_continuous_across_the_sphere_outline() {
    let radius = 20.0;
    let seam = radius * std::f32::consts::FRAC_1_SQRT_2;
    let inside = ball_point(Vec2::new(seam - 1e-3, 0.0), radius);
    let outside = ball_point(Vec2::new(seam + 1e-3, 0.0), radius);
    assert!(
        (inside.z - outside.z).abs() < 1e-2,
        "{inside:?} {outside:?}"
    );
    assert!((ball_point(Vec2::ZERO, radius).z - radius).abs() < 1e-6);
    // Far out the sheet flattens but never reaches the view plane.
    assert!(ball_point(Vec2::new(10.0 * radius, 0.0), radius).z > 0.0);
}

#[test]
fn a_point_on_the_ball_follows_the_cursor() {
    for offset in [Vec2::ZERO, Vec2::new(6.0, -3.0), Vec2::new(-9.0, 8.0)] {
        let grabbed = ball_point(offset, 20.0);
        for travel in [
            Vec3::new(1.5, 0.0, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
            Vec3::new(-0.8, 1.1, 0.0),
        ] {
            let moved = turn_following_grab(grabbed, travel, front_view()) * grabbed;
            assert!(
                (moved.truncate() - (grabbed + travel).truncate()).length() < 1e-3,
                "{grabbed:?} dragged by {travel:?} landed at {moved:?}"
            );
        }
    }
}

#[test]
fn a_hair_of_travel_still_turns_the_scan() {
    let grabbed = Vec3::new(0.0, 0.0, 20.0);
    let travel = Vec3::new(0.002, 0.0, 0.0);
    let turn = turn_following_grab(grabbed, travel, front_view());
    let (axis, angle) = turn.to_axis_angle();
    assert!(axis.dot(Vec3::Y) > 0.999, "{axis:?}");
    assert!((angle - 1.0e-4).abs() < 2.0e-6, "{angle}");
}

#[test]
fn the_near_surface_turns_the_way_the_cursor_moves() {
    for depth in [20.0, 0.0, -7.0] {
        let grabbed = Vec3::new(0.0, 0.0, depth);
        let right = turn_following_grab(grabbed, Vec3::new(2.0, 0.0, 0.0), front_view());
        let (axis, angle) = right.to_axis_angle();
        assert!(axis.dot(Vec3::Y) > 0.999, "rightward drag axis: {axis:?}");
        assert!((angle - (2.0_f32 / 20.0).asin()).abs() < 1e-4, "{angle}");

        let down = turn_following_grab(grabbed, Vec3::new(0.0, -2.0, 0.0), front_view());
        assert!(down.to_axis_angle().0.dot(Vec3::X) > 0.999);
    }

    // The same gesture seen through a rolled camera follows that camera.
    let near_pole = Vec3::new(0.0, 0.0, 20.0);
    let rolled = TurnFrame {
        camera_right: Vec3::Y,
        camera_up: -Vec3::X,
        ..front_view()
    };
    let turn = turn_following_grab(near_pole, Vec3::new(0.0, 2.0, 0.0), rolled);
    assert!((turn * near_pole).y > 1.9, "{:?}", turn * near_pole);
}

#[test]
fn no_grab_leaves_a_drag_direction_dead() {
    for grabbed in [
        Vec3::ZERO,
        Vec3::new(14.0, 0.0, 0.0),
        Vec3::new(20.0, 0.0, 0.0),
        Vec3::new(0.0, -26.0, 3.0),
    ] {
        for travel in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y] {
            let angle = turn_following_grab(grabbed, travel, front_view())
                .to_axis_angle()
                .1;
            assert!(angle > 5e-3, "{grabbed:?} dragged by {travel:?}: {angle}");
        }
    }
}

#[test]
fn a_drag_along_the_outline_rolls_about_the_view_axis() {
    let on_outline = Vec3::new(20.0, 0.0, 0.0);
    let turn = turn_following_grab(on_outline, Vec3::new(0.0, 2.0, 0.0), front_view());
    let (axis, angle) = turn.to_axis_angle();
    assert!(axis.dot(Vec3::Z) > 0.85, "roll axis: {axis:?}");
    assert!(angle > 0.05, "{angle}");
}

#[test]
fn a_grab_without_a_usable_position_turns_as_the_centre_does() {
    let travel = Vec3::new(0.5, 0.0, 0.0);
    let centred = turn_following_grab(Vec3::ZERO, travel, front_view());
    for grabbed in [
        Vec3::splat(f32::NAN),
        Vec3::new(f32::INFINITY, 0.0, 0.0),
        Vec3::new(1.0e9, 0.0, 0.0),
    ] {
        assert_eq!(turn_following_grab(grabbed, travel, front_view()), centred);
    }
    let (axis, angle) = centred.to_axis_angle();
    assert!(axis.dot(Vec3::Y) > 0.999, "{axis:?}");
    assert!((angle - (0.5_f32 / 20.0).asin()).abs() < 1e-4, "{angle}");
}

#[test]
fn a_large_drag_is_capped_at_the_tilt_step() {
    let turn = turn_following_grab(
        Vec3::new(0.0, 0.0, 20.0),
        Vec3::new(0.0, -4000.0, 0.0),
        front_view(),
    );
    assert!(
        (turn.to_axis_angle().1 - MAX_TILT_STEP_RAD).abs() < 1e-5,
        "an extreme drag must clamp to {MAX_TILT_STEP_RAD} rad"
    );
}

#[test]
fn a_degenerate_camera_or_scale_rotates_nothing() {
    let grabbed = Vec3::new(0.0, 0.0, 15.0);
    let travel = Vec3::new(1.0, 1.0, 0.0);
    for frame in [
        TurnFrame {
            toward_viewer: Vec3::ZERO,
            ..front_view()
        },
        TurnFrame {
            camera_right: Vec3::ZERO,
            ..front_view()
        },
        TurnFrame {
            camera_up: Vec3::ZERO,
            ..front_view()
        },
        // A mirrored basis would reverse the gesture.
        TurnFrame {
            toward_viewer: -Vec3::Z,
            ..front_view()
        },
        TurnFrame {
            radius: 0.0,
            ..front_view()
        },
        TurnFrame {
            radius: f32::NAN,
            ..front_view()
        },
        TurnFrame {
            centre: Vec3::splat(f32::NAN),
            ..front_view()
        },
    ] {
        assert_eq!(turn_following_grab(grabbed, travel, frame), Quat::IDENTITY);
    }
    assert_eq!(
        turn_following_grab(grabbed, Vec3::new(f32::NAN, 0.0, 0.0), front_view()),
        Quat::IDENTITY
    );
}

#[test]
fn a_turn_about_a_pivot_leaves_the_pivot_in_place() {
    let pivot = Vec3::new(2.0, -1.0, 0.5);
    let turn = Quat::from_axis_angle(Vec3::Y, 0.5);
    let step = rotation_about_pivot(turn, pivot);
    assert!((step.transform_point3(pivot) - pivot).length() < 1e-5);
    assert!(
        (step.transform_point3(Vec3::new(-9.0, 3.0, 0.0)) - Vec3::new(-9.0, 3.0, 0.0)).length()
            > 0.1
    );
}

#[test]
fn a_broken_pivot_or_rotation_produces_identity() {
    assert_eq!(
        rotation_about_pivot(Quat::IDENTITY, Vec3::splat(f32::NAN)),
        Affine3A::IDENTITY
    );
    assert_eq!(
        rotation_about_pivot(Quat::from_xyzw(f32::NAN, 0.0, 0.0, 1.0), Vec3::ZERO),
        Affine3A::IDENTITY
    );
}

#[test]
fn a_broken_or_overflowing_constraint_moves_nothing() {
    let tilted = Vec3::new(0.0, 0.6, 0.8);
    assert_eq!(
        constrain_translation(Vec3::new(f32::NAN, 0.0, 0.0), DragConstraint::Free, Vec3::Z),
        Vec3::ZERO
    );
    assert_eq!(
        constrain_translation(Vec3::new(1.0, 0.0, 3.0), DragConstraint::ZOnly, Vec3::ZERO),
        Vec3::ZERO
    );
    assert_eq!(
        constrain_translation(Vec3::X, DragConstraint::Free, Vec3::ZERO),
        Vec3::ZERO
    );
    assert_eq!(
        constrain_translation(Vec3::new(0.0, 0.0, f32::MAX), DragConstraint::ZOnly, tilted),
        Vec3::ZERO
    );
    assert_eq!(
        constrain_translation(
            Vec3::new(0.0, 0.0, f32::MAX),
            DragConstraint::XyPlane,
            tilted
        ),
        Vec3::ZERO
    );
}
