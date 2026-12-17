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

/// Paint section contours projected through `camera` into `rect`, colored per layer.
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

/// Paint the dashed cut disc rim, center marker and, when planted, four rim knobs.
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

/// Mix a surface tint toward the overlay slate so contours stay darker than the surface.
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
mod tests;
