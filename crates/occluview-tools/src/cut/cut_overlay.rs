//! Cut-view painting: section contours and the disc manipulator.

use eframe::egui;
use glam::Vec3;
use occluview_core::{Camera, SceneMeshId};
use occluview_mesh_edit::scene::SceneSection;

use crate::cut::cut_manipulator::DiscPose;
use crate::ui::palette;
use crate::viewer::project_world_to_viewport;

const DISC_SEGMENTS: u16 = 72;

/// Dash length of the disc rim, in points.
const DISC_DASH_PX: f32 = 7.0;

/// Gap length of the disc rim, in points.
const DISC_DASH_GAP_PX: f32 = 5.0;

/// Radius of the disc centre marker, in points.
const DISC_CENTER_RADIUS_PX: f32 = 5.0;

/// Stroke width of the disc centre marker, in points.
const DISC_CENTER_STROKE_PX: f32 = 1.5;

/// Halo radius of a planted knob, in points.
const DISC_KNOB_HALO_RADIUS_PX: f32 = 4.5;

/// Solid radius of a planted knob, in points.
const DISC_KNOB_RADIUS_PX: f32 = 3.0;

/// Threshold below which the plane seed falls back to the Y axis.
const PLANE_SEED_AXIS_THRESHOLD: f32 = 0.9;

/// Weight of each slate channel when mixing contour colors.
const CONTOUR_SLATE_WEIGHT: u16 = 2;

/// Divisor used to average the contour and slate channels.
const CONTOUR_MIX_DIVISOR: u16 = 3;

pub fn paint_section_contour(
    painter: &egui::Painter,
    camera: &Camera,
    rect: egui::Rect,
    section: &SceneSection,
    color_for: impl Fn(SceneMeshId) -> egui::Color32,
) {
    for layer in &section.per_layer {
        let color = color_for(layer.layer_id);
        for polyline in &layer.polylines {
            let mut screen: Vec<egui::Pos2> = Vec::with_capacity(polyline.points.len() + 1);
            let mut split = false;
            for point in &polyline.points {
                let world = point.as_vec3();
                if let Some((pos, _)) = project_world_to_viewport(camera, rect, world) {
                    screen.push(pos);
                } else {
                    split = true;
                    draw_polyline(painter, &screen, false, color);
                    screen.clear();
                }
            }
            draw_polyline(painter, &screen, polyline.closed && !split, color);
        }
    }
}

fn draw_polyline(
    painter: &egui::Painter,
    points: &[egui::Pos2],
    closed: bool,
    color: egui::Color32,
) {
    if points.len() < 2 {
        return;
    }
    let mut pts = points.to_vec();
    if closed {
        pts.push(pts[0]);
    }
    painter.add(egui::Shape::line(
        pts.clone(),
        egui::Stroke::new(
            crate::ui::theme::metrics::SPACE_XS,
            palette::CUT_OVERLAY_HALO,
        ),
    ));
    painter.add(egui::Shape::line(
        pts,
        egui::Stroke::new(crate::ui::theme::metrics::SPACE_2XS, color),
    ));
}

pub fn paint_disc(
    painter: &egui::Painter,
    camera: &Camera,
    rect: egui::Rect,
    pose: DiscPose,
    planted: bool,
) {
    let (u, v) = plane_basis(pose.plane_normal);
    let mut rim: Vec<egui::Pos2> = Vec::with_capacity(usize::from(DISC_SEGMENTS) + 1);
    for i in 0..DISC_SEGMENTS {
        let theta = std::f32::consts::TAU * f32::from(i) / f32::from(DISC_SEGMENTS);
        let world = pose.center + (u * theta.cos() + v * theta.sin()) * pose.radius_mm;
        match project_world_to_viewport(camera, rect, world) {
            Some((pos, _)) => rim.push(pos),
            _ => return,
        }
    }
    rim.push(rim[0]);

    painter.add(egui::Shape::line(
        rim.clone(),
        egui::Stroke::new(
            crate::ui::theme::metrics::SPACE_XS,
            palette::CUT_OVERLAY_HALO,
        ),
    ));
    painter.extend(egui::Shape::dashed_line(
        &rim,
        egui::Stroke::new(
            crate::ui::theme::metrics::SPACE_2XS,
            palette::CUT_OVERLAY_SLATE,
        ),
        DISC_DASH_PX,
        DISC_DASH_GAP_PX,
    ));

    if let Some((center, _)) = project_world_to_viewport(camera, rect, pose.center) {
        painter.circle_filled(center, DISC_CENTER_RADIUS_PX, palette::CUT_DISC_CENTER_FILL);
        painter.circle_stroke(
            center,
            DISC_CENTER_RADIUS_PX,
            egui::Stroke::new(DISC_CENTER_STROKE_PX, palette::CUT_OVERLAY_SLATE),
        );
    }

    if planted {
        for i in 0u16..4 {
            let theta = std::f32::consts::FRAC_PI_2 * f32::from(i);
            let world = pose.center + (u * theta.cos() + v * theta.sin()) * pose.radius_mm;
            if let Some((pos, _)) = project_world_to_viewport(camera, rect, world) {
                painter.circle_filled(pos, DISC_KNOB_HALO_RADIUS_PX, palette::CUT_OVERLAY_HALO);
                painter.circle_filled(pos, DISC_KNOB_RADIUS_PX, palette::CUT_OVERLAY_SLATE);
            }
        }
    }
}

fn plane_basis(normal: Vec3) -> (Vec3, Vec3) {
    let n = normal.normalize_or(Vec3::Y);
    let seed = if n.x.abs() < PLANE_SEED_AXIS_THRESHOLD {
        Vec3::X
    } else {
        Vec3::Y
    };
    let u = (seed - n * seed.dot(n)).normalize_or(Vec3::X);
    let v = n.cross(u).normalize_or(Vec3::Z);
    (u, v)
}

pub fn contour_color(tint: [f32; palette::RGBA_CHANNELS]) -> egui::Color32 {
    let channel = |value: f32| -> u8 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "The clamped channel is rounded into an 8-bit color."
        )]
        {
            (value.clamp(0.0, 1.0) * palette::CHANNEL_MAX_F32).round() as u8
        }
    };
    let mix = |value: u8, slate: u8| -> u8 {
        u8::try_from(
            (u16::from(value) + u16::from(slate) * CONTOUR_SLATE_WEIGHT) / CONTOUR_MIX_DIVISOR,
        )
        .unwrap_or(u8::MAX)
    };
    let slate = palette::CUT_OVERLAY_SLATE;
    egui::Color32::from_rgb(
        mix(channel(tint[0]), slate.r()),
        mix(channel(tint[1]), slate.g()),
        mix(channel(tint[2]), slate.b()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_basis_is_orthonormal_and_in_plane() {
        for normal in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(1.0, 2.0, 3.0)] {
            let n = normal.normalize();
            let (u, v) = plane_basis(n);
            assert!((u.length() - 1.0).abs() < 1e-5, "u unit");
            assert!((v.length() - 1.0).abs() < 1e-5, "v unit");
            assert!(u.dot(n).abs() < 1e-5, "u in plane");
            assert!(v.dot(n).abs() < 1e-5, "v in plane");
            assert!(u.dot(v).abs() < 1e-5, "u perp v");
        }
    }

    #[test]
    fn contour_color_darkens_toward_slate() {
        let c = contour_color([1.0, 1.0, 1.0, 1.0]);
        assert!(c.r() < 200 && c.r() > 80, "r={}", c.r());
        let red = contour_color([1.0, 0.0, 0.0, 1.0]);
        assert!(red.r() > red.g() && red.r() > red.b());
    }

    #[test]
    fn the_contour_is_the_tint_it_outlines_and_not_a_brighter_one() {
        let cobalt = [0.03_f32, 0.15, 0.79, 1.0];
        let contour = contour_color(cobalt);
        for (channel, drawn) in [(0_usize, contour.r()), (1, contour.g()), (2, contour.b())] {
            let surface = (cobalt[channel] * 255.0).round();
            assert!(
                f32::from(drawn) <= surface.mul_add(0.34, 30.0),
                "channel {channel}: the contour is {drawn} against a surface \
                 byte of {surface}; it should be that byte mixed toward slate, \
                 not a re-encoded one"
            );
        }
    }

    #[test]
    fn two_neighbouring_stone_shades_still_get_different_contours() {
        let stone = contour_color([0.82, 0.68, 0.42, 1.0]);
        let plaster = contour_color([0.86, 0.83, 0.76, 1.0]);
        let spread = i32::from(stone.b()).abs_diff(i32::from(plaster.b()));
        assert!(
            spread > 20,
            "two stone shades produced contours {spread} levels apart"
        );
    }

    fn behind_eye_camera() -> Camera {
        Camera {
            distance: 10.0,
            yaw: 0.0,
            pitch: 0.0,
            orthographic_height: 40.0,
            ..Camera::default()
        }
    }

    fn test_layer_id() -> SceneMeshId {
        use occluview_core::{Mesh, Scene, SceneMesh};
        let mut scene = Scene::new();
        let index = scene.add(SceneMesh::new(Mesh::empty()));
        scene.meshes()[index].id()
    }

    #[test]
    fn contours_and_disc_paint_behind_the_orthographic_eye() {
        use glam::DVec3;
        use occluview_mesh_edit::scene::{LayerSection, SceneSection};

        let camera = behind_eye_camera();
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
        let section = SceneSection {
            per_layer: vec![LayerSection {
                layer_id: test_layer_id(),
                polylines: vec![occluview_mesh_edit::SectionPolyline {
                    points: vec![DVec3::new(-5.0, 0.0, 50.0), DVec3::new(5.0, 0.0, 50.0)],
                    closed: false,
                }],
            }],
        };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_section_contour(ui.painter(), &camera, rect, &section, |_| {
                egui::Color32::RED
            });
        });
        output.textures_delta.clear();
        assert!(
            !output.shapes.is_empty(),
            "a visible contour behind the orthographic eye must still paint"
        );

        let pose = DiscPose {
            center: Vec3::new(0.0, 0.0, 50.0),
            plane_normal: Vec3::Z,
            radius_mm: 4.0,
        };
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_disc(ui.painter(), &camera, rect, pose, true);
        });
        output.textures_delta.clear();
        assert!(
            !output.shapes.is_empty(),
            "a visible cut disc behind the orthographic eye must still paint"
        );
    }

    #[test]
    fn a_split_closed_contour_does_not_close_a_visible_fragment() {
        use glam::DVec3;
        use occluview_mesh_edit::scene::{LayerSection, SceneSection};

        let camera = behind_eye_camera();
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
        let section = SceneSection {
            per_layer: vec![LayerSection {
                layer_id: test_layer_id(),
                polylines: vec![occluview_mesh_edit::SectionPolyline {
                    points: vec![
                        DVec3::new(-5.0, 0.0, 0.0),
                        DVec3::new(5.0, 0.0, 0.0),
                        DVec3::new(f64::NAN, 0.0, 0.0),
                        DVec3::new(-3.0, 3.0, 0.0),
                        DVec3::new(3.0, 3.0, 0.0),
                    ],
                    closed: true,
                }],
            }],
        };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_section_contour(ui.painter(), &camera, rect, &section, |_| {
                egui::Color32::RED
            });
        });
        output.textures_delta.clear();
        let paths: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Path(path) => Some(path),
                _ => None,
            })
            .collect();
        assert_eq!(paths.len(), 4, "two runs, each with halo and stroke");
        assert!(
            paths.iter().all(|path| path.points.len() == 2),
            "a split closed contour must leave each visible run open"
        );
    }
}
