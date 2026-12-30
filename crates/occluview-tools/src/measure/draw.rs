//! Shared drawing primitives for the viewport measure overlay, the Section-panel
//! ruler, and the Align pair markers. Coordinates are projected panel pixels; the
//! caller owns the world-to-pixel mapping.

use eframe::egui;

use crate::ui::palette;
use crate::ui::theme;

/// Halo radius around a measurement anchor in points.
const ANCHOR_HALO_PX: f32 = 4.5;

/// Default upward normal when two label anchors coincide.
const FALLBACK_NORMAL_Y: f32 = -1.0;

/// Radius of a measurement anchor dot in points.
const ANCHOR_DOT_PX: f32 = 2.75;

/// Stroke width of a measurement segment in points.
const SEGMENT_STROKE_PX: f32 = 1.4;

/// Halo width behind a measurement segment in points.
const SEGMENT_HALO_PX: f32 = 3.2;

/// Font size of measurement labels in points.
const LABEL_TEXT_PX: f32 = 11.0;

/// Vertical offset from an anchor to its label center, in pixels.
pub const LABEL_LIFT_PX: f32 = 14.0;

const LABEL_PAD: egui::Vec2 = egui::Vec2::new(4.0, 2.0);

/// Radius of the angle arc between two measured directions in points.
const ANGLE_ARC_RADIUS_PX: f32 = 18.0;

/// Minimum direction length used for parallel checks.
const DIRECTION_EPSILON: f32 = 1.0e-3;

/// Opacity of the dashed extension preview.
const EXTENSION_OPACITY: f32 = 0.7;

/// Stroke width of the rubber-band preview, in points.
const RUBBER_BAND_STROKE_PX: f32 = 1.1;

/// Dash length of the rubber-band preview, in points.
const RUBBER_BAND_DASH_PX: f32 = 5.0;

/// Thin measurement segment: white halo under a hairline accent.
pub fn segment(painter: &egui::Painter, a: egui::Pos2, b: egui::Pos2) {
    painter.line_segment(
        [a, b],
        egui::Stroke::new(SEGMENT_HALO_PX, palette::MEASURE_HALO),
    );
    painter.line_segment(
        [a, b],
        egui::Stroke::new(
            SEGMENT_STROKE_PX,
            theme::ThemeTokens::from_painter(painter).accent(),
        ),
    );
}

fn haloed_line(painter: &egui::Painter, points: &[egui::Pos2]) {
    painter.add(egui::Shape::line(
        points.to_vec(),
        egui::Stroke::new(SEGMENT_HALO_PX, palette::MEASURE_HALO),
    ));
    painter.add(egui::Shape::line(
        points.to_vec(),
        egui::Stroke::new(
            SEGMENT_STROKE_PX,
            theme::ThemeTokens::from_painter(painter).accent(),
        ),
    ));
}

/// Anchor marker: a white halo behind an accent dot at `pos`.
pub fn anchor_dot(painter: &egui::Painter, pos: egui::Pos2) {
    painter.circle_filled(pos, ANCHOR_HALO_PX, egui::Color32::WHITE);
    painter.circle_filled(
        pos,
        ANCHOR_DOT_PX,
        theme::ThemeTokens::from_painter(painter).accent(),
    );
}

/// Accent dot at `pos` without the white halo.
pub(super) fn accent_dot(painter: &egui::Painter, pos: egui::Pos2) {
    painter.circle_filled(
        pos,
        ANCHOR_DOT_PX,
        theme::ThemeTokens::from_painter(painter).accent(),
    );
}

/// Draw `text` centered on `anchor` in a themed panel chip with a hairline border.
pub fn label_chip(painter: &egui::Painter, anchor: egui::Pos2, text: &str, ink: egui::Color32) {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(LABEL_TEXT_PX),
        ink,
    );
    let bg = egui::Rect::from_center_size(anchor, galley.size() + LABEL_PAD * 2.0);
    painter.rect_filled(
        bg,
        theme::metrics::RADIUS_SMALL_PX,
        theme::ThemeTokens::from_painter(painter).panel_fill(),
    );
    painter.rect_stroke(
        bg,
        theme::metrics::RADIUS_SMALL_PX,
        egui::Stroke::new(
            1.0_f32,
            theme::ThemeTokens::from_painter(painter).hairline(),
        ),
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
        .map_or(egui::vec2(0.0, FALLBACK_NORMAL_Y), |along| {
            egui::vec2(-along.y, along.x)
        });
    let flip = match away_from {
        Some(other) => (other - mid).dot(normal) > 0.0,
        // Horizontal segment: label above.
        None if normal.x.abs() < DIRECTION_EPSILON => normal.y > 0.0,
        None => normal.x < 0.0,
    };
    if flip {
        normal = -normal;
    }
    let half_extent = normal.x.abs() * size.x * 0.5 + normal.y.abs() * size.y * 0.5;
    mid + normal * (theme::metrics::SPACE_S + half_extent)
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
        theme::ThemeTokens::from_painter(painter).text(),
    );
    let size = galley.size() + LABEL_PAD * 2.0;
    label_chip(
        painter,
        label_center_beside(a, b, size, away_from),
        text,
        theme::ThemeTokens::from_painter(painter).text(),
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
        corner + along * theme::metrics::SPACE_M,
        corner + (along + toward) * theme::metrics::SPACE_M,
        corner + toward * theme::metrics::SPACE_M,
    ];
    haloed_line(painter, &points);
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
    haloed_line(painter, &points);
    angle_label_anchor(corner, from, to)
}

/// Label position for the angle at `corner`: on the bisector past the arc.
/// `None` when a direction collapses; opposing directions bisect along the swept normal.
pub(super) fn angle_label_anchor(
    corner: egui::Pos2,
    from: egui::Vec2,
    to: egui::Vec2,
) -> Option<egui::Pos2> {
    let (from, to) = (normalized_direction(from)?, normalized_direction(to)?);
    // Opposed directions leave no bisector; take the side `angle_arc` sweeps through.
    let bisector = normalized_direction(from + to).unwrap_or_else(|| {
        let cross = from.x.mul_add(to.y, -(from.y * to.x));
        if cross.is_sign_negative() {
            from.rot90()
        } else {
            -from.rot90()
        }
    });
    Some(corner + bisector * (ANGLE_ARC_RADIUS_PX + theme::metrics::SPACE_XL))
}

/// `v` scaled to unit length; `None` when the length is non-finite or not above 1.0e-3.
fn normalized_direction(v: egui::Vec2) -> Option<egui::Vec2> {
    let length = v.length();
    (length.is_finite() && length > DIRECTION_EPSILON).then(|| v / length)
}

/// Dashed accent extension from `from` to `to` at reduced opacity.
pub(super) fn extension(painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2) {
    dashed(
        painter,
        from,
        to,
        egui::Stroke::new(
            1.0_f32,
            theme::ThemeTokens::from_painter(painter)
                .accent()
                .gamma_multiply(EXTENSION_OPACITY),
        ),
        theme::metrics::SPACE_XS,
    );
}

/// Dashed accent preview segment from `from` to `to`.
pub(super) fn rubber_band(painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2) {
    dashed(
        painter,
        from,
        to,
        egui::Stroke::new(
            RUBBER_BAND_STROKE_PX,
            theme::ThemeTokens::from_painter(painter).accent(),
        ),
        RUBBER_BAND_DASH_PX,
    );
}

/// Dashed stroke (dash length `dash`, 4 px gap), clipped to the painter's clip
/// rect expanded by `dash` plus the gap; an off-screen segment costs no shapes.
fn dashed(painter: &egui::Painter, a: egui::Pos2, b: egui::Pos2, stroke: egui::Stroke, dash: f32) {
    let gap = theme::metrics::SPACE_XS;
    let visible = painter.clip_rect().expand(dash + gap);
    if let Some((a, b)) = clip_segment(a, b, visible) {
        painter.extend(egui::Shape::dashed_line(&[a, b], stroke, dash, gap));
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
    if !(rect.is_finite() && a.is_finite() && d.x.is_finite() && d.y.is_finite()) {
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
pub fn thickness_ray(painter: &egui::Painter, entry: egui::Pos2, exit: egui::Pos2, label: &str) {
    segment(painter, entry, exit);
    accent_dot(painter, exit);
    anchor_dot(painter, entry);
    label_chip(
        painter,
        egui::pos2(entry.x, entry.y - LABEL_LIFT_PX),
        label,
        theme::ThemeTokens::from_painter(painter).text(),
    );
}

#[cfg(test)]
mod tests;
