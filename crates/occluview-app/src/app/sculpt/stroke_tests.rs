//! Sculpt stroke tests: localized rays, clip planes, and visibility checks.

#![expect(
    clippy::float_cmp,
    reason = "Tests compare exact binary values on purpose."
)]

use eframe::egui;
use glam::{Affine3A, Quat, Vec3};
use occluview_core::{Camera, Mesh, Vertex};
use occluview_render::ClipPlane;

use crate::app::sculpt::stroke::{
    BrushSettings, LocalBrushRayInput, local_brush_ray_step, local_clip_plane,
    local_ray_hit_is_visible,
};
use crate::sculpt::kernel::BrushMode;
use crate::sculpt::tool::{SculptTip, SculptToolKind};

fn transformed_camera() -> Camera {
    Camera {
        target: Vec3::ZERO,
        distance: 10.0,
        orientation: Some(Quat::IDENTITY),
        near: -5.0,
        far: 15.0,
        orthographic_height: 20.0,
        ..Camera::default()
    }
}

#[test]
fn negative_near_ray_keeps_the_visible_interval_after_layer_transform() {
    let camera = transformed_camera();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0));
    let local_to_world = Affine3A::from_scale_rotation_translation(
        Vec3::splat(2.0),
        Quat::IDENTITY,
        Vec3::new(3.0, -4.0, 2.0),
    );
    let step = local_brush_ray_step(LocalBrushRayInput {
        camera: &camera,
        viewport_rect: viewport,
        pointer: viewport.center(),
        world_to_local: local_to_world.inverse(),
        local_per_world: 0.5,
        clip_plane: ClipPlane::disabled(),
        brush: BrushSettings {
            kind: SculptToolKind::AddRemove,
            tip: SculptTip::Ball,
            shift: false,
            command: false,
            radius_world_mm: 0.75,
            strength: 0.35,
            hold: false,
        },
    })
    .expect("the camera's visible ray spans behind and ahead of its eye");

    assert_eq!(step.near_mm, 0.0);
    assert_eq!(step.far_mm, 10.0);
    assert!((step.origin[0] + 1.5).abs() < 1e-5);
    assert!((step.origin[1] - 2.0).abs() < 1e-5);
    assert!((step.origin[2] - 6.5).abs() < 1e-5);
    assert_eq!(step.direction, [0.0, 0.0, -1.0]);
    assert_eq!(step.radius_mm, 0.375);
    let clip = local_clip_plane(
        local_to_world.inverse(),
        ClipPlane::new([0.0, 0.0, 1.0], 9.0),
    )
    .expect("an enabled plane must localize");
    assert_eq!(clip, [0.0, 0.0, 2.0, -7.0]);
    assert!(local_ray_hit_is_visible(
        Vec3::new(-1.5, 2.0, 3.5),
        Vec3::from_array(step.origin),
        Vec3::from_array(step.direction),
        step.far_mm,
        Some(clip),
    ));
    assert!(!local_ray_hit_is_visible(
        Vec3::new(-1.5, 2.0, 2.5),
        Vec3::from_array(step.origin),
        Vec3::from_array(step.direction),
        step.far_mm,
        Some(clip),
    ));
    assert!(!local_ray_hit_is_visible(
        Vec3::new(-1.5, 2.0, -4.0),
        Vec3::from_array(step.origin),
        Vec3::from_array(step.direction),
        step.far_mm,
        None,
    ));
}

#[test]
fn clipped_front_triangle_does_not_hide_the_visible_back_hit() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(-1.0, -1.0, 2.0)),
            Vertex::at(Vec3::new(1.0, -1.0, 2.0)),
            Vertex::at(Vec3::new(1.0, 1.0, 2.0)),
            Vertex::at(Vec3::new(-1.0, 1.0, 2.0)),
            Vertex::at(Vec3::new(-1.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(1.0, -1.0, 0.0)),
            Vertex::at(Vec3::new(1.0, 1.0, 0.0)),
            Vertex::at(Vec3::new(-1.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
    )
    .expect("two stacked quads form a pickable mesh");
    let origin = Vec3::new(0.0, 0.0, 4.0);
    let direction = -Vec3::Z;
    let clip = local_clip_plane(Affine3A::IDENTITY, ClipPlane::new([0.0, 0.0, -1.0], -1.0));
    let keep = |point| local_ray_hit_is_visible(point, origin, direction, 10.0, clip);

    let (triangle, point) = mesh
        .pick_ray_local(origin, direction, keep)
        .expect("BVH traversal must continue after rejecting the clipped front");
    assert!(triangle >= 2);
    assert_eq!(point, Vec3::ZERO);
}

#[test]
fn ctrl_preserves_skirt_except_when_add_remove_resolves_to_relax() {
    let camera = transformed_camera();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0));
    let step = |shift, command| {
        local_brush_ray_step(LocalBrushRayInput {
            camera: &camera,
            viewport_rect: viewport,
            pointer: viewport.center(),
            world_to_local: Affine3A::IDENTITY,
            local_per_world: 1.0,
            clip_plane: ClipPlane::default(),
            brush: BrushSettings {
                kind: SculptToolKind::AddRemove,
                tip: SculptTip::Ball,
                shift,
                command,
                radius_world_mm: 0.75,
                strength: 0.35,
                hold: false,
            },
        })
        .expect("the pointer ray is valid")
    };
    assert!(step(false, true).preserve_skirt);
    let relax = step(true, true);
    assert_eq!(relax.mode, BrushMode::Relax);
    assert!(!relax.preserve_skirt);
}

#[test]
fn local_brush_ray_step_rejects_non_finite_or_degenerate_input() {
    let camera = transformed_camera();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0));
    let step = |camera: Camera, radius_world_mm: f32, strength: f32| {
        local_brush_ray_step(LocalBrushRayInput {
            camera: &camera,
            viewport_rect: viewport,
            pointer: viewport.center(),
            world_to_local: Affine3A::IDENTITY,
            local_per_world: 1.0,
            clip_plane: ClipPlane::default(),
            brush: BrushSettings {
                kind: SculptToolKind::AddRemove,
                tip: SculptTip::Ball,
                shift: false,
                command: false,
                radius_world_mm,
                strength,
                hold: false,
            },
        })
    };

    assert!(
        step(
            Camera {
                near: f32::NAN,
                ..camera
            },
            0.75,
            0.35
        )
        .is_none()
    );
    assert!(
        step(
            Camera {
                near: 5.0,
                far: 1.0,
                ..camera
            },
            0.75,
            0.35
        )
        .is_none()
    );
    assert!(step(camera, 0.0, 0.35).is_none());
    assert!(step(camera, f32::NAN, 0.35).is_none());
    assert!(step(camera, f32::INFINITY, 0.35).is_none());
    assert!(step(camera, 0.75, f32::NAN).is_none());
}
