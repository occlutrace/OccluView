//! Shared drawing primitives for the viewport measure overlay, the Section-panel
//! ruler, and the Align pair markers. Coordinates are projected panel pixels; the
//! caller owns the world-to-pixel mapping.

use eframe::egui;

use crate::ui::ui_theme;

const ANCHOR_HALO_PX: f32 = 4.5;

const ANCHOR_DOT_PX: f32 = 2.75;

const SEGMENT_STROKE_PX: f32 = 1.4;

const SEGMENT_HALO_PX: f32 = 3.2;

const LABEL_TEXT_PX: f32 = 11.0;

/// Vertical offset from an anchor to its label center, in pixels.
pub(crate) const LABEL_LIFT_PX: f32 = 14.0;

const LABEL_PAD: egui::Vec2 = egui::Vec2::new(4.0, 2.0);

const LABEL_SIDE_GAP_PX: f32 = 6.0;

const RIGHT_ANGLE_LEG_PX: f32 = 8.0;

const ANGLE_ARC_RADIUS_PX: f32 = 18.0;

const ANGLE_LABEL_GAP_PX: f32 = 16.0;

/// Thin measurement segment: white halo under a hairline accent.
pub(crate) fn segment(painter: &egui::Painter, a: egui::Pos2, b: egui::Pos2) {
    painter.line_segment(
        [a, b],
        egui::Stroke::new(
            SEGMENT_HALO_PX,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 170),
        ),
    );
    painter.line_segment(
        [a, b],
        egui::Stroke::new(SEGMENT_STROKE_PX, ui_theme::ThemeTokens::from_painter(painter).accent()),
    );
}

/// Anchor marker: a white halo behind an accent dot at `pos`.
pub(crate) fn anchor_dot(painter: &egui::Painter, pos: egui::Pos2) {
    painter.circle_filled(pos, ANCHOR_HALO_PX, egui::Color32::WHITE);
    painter.circle_filled(
        pos,
        ANCHOR_DOT_PX,
        ui_theme::ThemeTokens::from_painter(painter).accent(),
    );
}

/// Accent dot at `pos` without the white halo.
pub(super) fn accent_dot(painter: &egui::Painter, pos: egui::Pos2) {
    painter.circle_filled(
        pos,
        ANCHOR_DOT_PX,
        ui_theme::ThemeTokens::from_painter(painter).accent(),
    );
}

/// Draw `text` centered on `anchor` in a themed panel chip with a hairline border.
pub(crate) fn label_chip(
    painter: &egui::Painter,
    anchor: egui::Pos2,
    text: &str,
    ink: egui::Color32,
) {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(LABEL_TEXT_PX),
        ink,
    );
    let bg = egui::Rect::from_center_size(anchor, galley.size() + LABEL_PAD * 2.0);
    painter.rect_filled(bg, 3.0, ui_theme::ThemeTokens::from_painter(painter).panel_fill());
    painter.rect_stroke(
        bg,
        3.0,
        egui::Stroke::new(1.0_f32, ui_theme::ThemeTokens::from_painter(painter).hairline()),
        egui::StrokeKind::Middle,
    );
    painter.text(
        anchor,
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(LABEL_TEXT_PX),
        ink,
    );
}

/// Center for a `size` label beside the midpoint of `a`-`b`, clear of it by
/// [`LABEL_SIDE_GAP_PX`]. Places away from `away_from`; default right, or above
/// when the segment is horizontal.
fn label_center_beside(
    a: egui::Pos2,
    b: egui::Pos2,
    size: egui::Vec2,
    away_from: Option<egui::Pos2>,
) -> egui::Pos2 {
    let mid = a.lerp(b, 0.5);
    let mut normal = normalized_direction(b - a)
        .map_or(egui::vec2(0.0, -1.0), |along| egui::vec2(-along.y, along.x));
    let flip = match away_from {
        Some(other) => (other - mid).dot(normal) > 0.0,
        // Horizontal segment: label above.
        None if normal.x.abs() < 1.0e-3 => normal.y > 0.0,
        None => normal.x < 0.0,
    };
    if flip {
        normal = -normal;
    }
    let half_extent = normal.x.abs() * size.x * 0.5 + normal.y.abs() * size.y * 0.5;
    mid + normal * (LABEL_SIDE_GAP_PX + half_extent)
}

/// Draw `text` beside the midpoint of `a`-`b`, on the side away from `away_from`.
pub(super) fn label_chip_beside(
    painter: &egui::Painter,
    a: egui::Pos2,
    b: egui::Pos2,
    text: &str,
    away_from: Option<egui::Pos2>,
) {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(LABEL_TEXT_PX),
        ui_theme::ThemeTokens::from_painter(painter).text(),
    );
    let size = galley.size() + LABEL_PAD * 2.0;
    label_chip(
        painter,
        label_center_beside(a, b, size, away_from),
        text,
        ui_theme::ThemeTokens::from_painter(painter).text(),
    );
}

/// Right-angle mark at `corner`; skipped when a direction collapses.
pub(super) fn right_angle_mark(
    painter: &egui::Painter,
    corner: egui::Pos2,
    along: egui::Vec2,
    toward: egui::Vec2,
) {
    let (Some(along), Some(toward)) = (normalized_direction(along), normalized_direction(toward))
    else {
        return;
    };
    let points = vec![
        corner + along * RIGHT_ANGLE_LEG_PX,
        corner + (along + toward) * RIGHT_ANGLE_LEG_PX,
        corner + toward * RIGHT_ANGLE_LEG_PX,
    ];
    painter.add(egui::Shape::line(
        points.clone(),
        egui::Stroke::new(
            SEGMENT_HALO_PX,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 170),
        ),
    ));
    painter.add(egui::Shape::line(
        points,
        egui::Stroke::new(SEGMENT_STROKE_PX, ui_theme::ThemeTokens::from_painter(painter).accent()),
    ));
}

/// Arc at `corner` over the angle between two directions. Returns the label
/// position past the arc; `None` when either direction collapses.
pub(super) fn angle_arc(
    painter: &egui::Painter,
    corner: egui::Pos2,
    from: egui::Vec2,
    to: egui::Vec2,
) -> Option<egui::Pos2> {
    const STEPS: u8 = 16;
    let (from, to) = (normalized_direction(from)?, normalized_direction(to)?);
    let start = from.y.atan2(from.x);
    let sweep = from.x.mul_add(to.y, -(from.y * to.x)).atan2(from.dot(to));
    let points: Vec<egui::Pos2> = (0..=STEPS)
        .map(|step| {
            let angle = sweep.mul_add(f32::from(step) / f32::from(STEPS), start);
            corner + egui::vec2(angle.cos(), angle.sin()) * ANGLE_ARC_RADIUS_PX
        })
        .collect();
    painter.add(egui::Shape::line(
        points.clone(),
        egui::Stroke::new(
            SEGMENT_HALO_PX,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 170),
        ),
    ));
    painter.add(egui::Shape::line(
        points,
        egui::Stroke::new(SEGMENT_STROKE_PX, ui_theme::ThemeTokens::from_painter(painter).accent()),
    ));
    angle_label_anchor(corner, from, to)
}

/// Label position for the angle at `corner`: on the bisector past the arc.
/// `None` when a direction collapses; opposing directions bisect along the normal.
pub(super) fn angle_label_anchor(
    corner: egui::Pos2,
    from: egui::Vec2,
    to: egui::Vec2,
) -> Option<egui::Pos2> {
    let (from, to) = (normalized_direction(from)?, normalized_direction(to)?);
    let bisector = normalized_direction(from + to).unwrap_or_else(|| from.rot90());
    Some(corner + bisector * (ANGLE_ARC_RADIUS_PX + ANGLE_LABEL_GAP_PX))
}

/// `v` scaled to unit length; `None` when the length is non-finite or not above 1.0e-3.
fn normalized_direction(v: egui::Vec2) -> Option<egui::Vec2> {
    let length = v.length();
    (length.is_finite() && length > 1.0e-3).then(|| v / length)
}

/// Dashed accent extension from `from` to `to` at reduced opacity.
pub(super) fn extension(painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2) {
    dashed(
        painter,
        from,
        to,
        egui::Stroke::new(
            1.0_f32,
            ui_theme::ThemeTokens::from_painter(painter).accent().gamma_multiply(0.7),
        ),
        4.0,
    );
}

/// Dashed accent preview segment from `from` to `to`.
pub(super) fn rubber_band(painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2) {
    dashed(
        painter,
        from,
        to,
        egui::Stroke::new(1.1_f32, ui_theme::ThemeTokens::from_painter(painter).accent()),
        5.0,
    );
}

/// Dashed stroke (dash length `dash`, 4 px gap), clipped to the painter's clip
/// rect expanded by `dash` plus the gap; an off-screen segment costs no shapes.
fn dashed(painter: &egui::Painter, a: egui::Pos2, b: egui::Pos2, stroke: egui::Stroke, dash: f32) {
    const GAP_PX: f32 = 4.0;
    let visible = painter.clip_rect().expand(dash + GAP_PX);
    if let Some((a, b)) = clip_segment(a, b, visible) {
        painter.extend(egui::Shape::dashed_line(&[a, b], stroke, dash, GAP_PX));
    }
}

/// Part of segment `a`-`b` inside `rect` (Liang-Barsky); `None` when none is,
/// or when the segment is not finite.
fn clip_segment(
    a: egui::Pos2,
    b: egui::Pos2,
    rect: egui::Rect,
) -> Option<(egui::Pos2, egui::Pos2)> {
    let d = b - a;
    if !(a.is_finite() && d.x.is_finite() && d.y.is_finite()) {
        return None;
    }
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for (p, q) in [
        (-d.x, a.x - rect.min.x),
        (d.x, rect.max.x - a.x),
        (-d.y, a.y - rect.min.y),
        (d.y, rect.max.y - a.y),
    ] {
        if p.abs() <= f32::EPSILON {
            // Parallel to this edge: inside the slab or not at all.
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            enter = enter.max(r);
        } else {
            leave = leave.min(r);
        }
        if enter > leave {
            return None;
        }
    }
    Some((a + d * enter, a + d * leave))
}

/// Thickness ray: chord, anchor dot at `entry`, accent dot at `exit`, pill above.
pub(crate) fn thickness_ray(
    painter: &egui::Painter,
    entry: egui::Pos2,
    exit: egui::Pos2,
    label: &str,
) {
    segment(painter, entry, exit);
    accent_dot(painter, exit);
    anchor_dot(painter, entry);
    label_chip(
        painter,
        egui::pos2(entry.x, entry.y - LABEL_LIFT_PX),
        label,
        ui_theme::ThemeTokens::from_painter(painter).text(),
    );
}

#[cfg(test)]
#[path = "draw_tests.rs"]
mod tests;
