//! Focus marks for widgets whose own painting does not change with keyboard focus.

use egui;

use super::{ThemeTokens, metrics, paint_focus_ring};

/// Share of the toggle's icon box the triangle fills, as egui draws its own.
const DISCLOSURE_ICON_SCALE: f32 = 0.75;

/// Sense of a popup surface: it catches clicks and stays out of the Tab order, where it showed no
/// focus.
pub const SURFACE_SENSE: egui::Sense = egui::Sense::CLICK;

/// Ring whatever has the focus in a window's title bar. egui lets the drag strip and the close
/// button there take the focus, and draws nothing readable for either.
pub fn ring_window_title(ctx: &egui::Context, window: &egui::Response) {
    let Some(focused) = ctx
        .memory(egui::Memory::focused)
        .and_then(|id| ctx.read_response(id))
    else {
        return;
    };
    if focused.layer_id == window.layer_id
        && focused.rect.center().y < window.rect.top() + metrics::WINDOW_TITLE_BAND_PX
    {
        paint_focus_ring(
            &ctx.layer_painter(window.layer_id),
            &focused,
            focused.interact_rect,
            metrics::RADIUS_CELL_PX,
            ThemeTokens::from_context(ctx).accent(),
        );
    }
}

/// Where a [`RingedButton`] draws its ring.
#[derive(Clone, Copy)]
enum Ring {
    /// Inside an accent fill, in the ink that reads on it.
    OnAccent,
    /// Just outside a button, in the accent.
    Around,
}

/// A button that looks the same when focused, because it fixes its own fill or has no frame, and
/// so draws the focus ring itself.
pub struct RingedButton<'a> {
    button: egui::Button<'a>,
    ring: Ring,
}

impl<'a> RingedButton<'a> {
    /// A button filled with the accent.
    #[must_use]
    pub fn on_accent(button: egui::Button<'a>) -> Self {
        Self {
            button,
            ring: Ring::OnAccent,
        }
    }

    /// A button with a color of its own, or a frameless link.
    #[must_use]
    pub fn around(button: egui::Button<'a>) -> Self {
        Self {
            button,
            ring: Ring::Around,
        }
    }

    /// Set the minimum size of the button.
    #[must_use]
    pub fn min_size(mut self, size: egui::Vec2) -> Self {
        self.button = self.button.min_size(size);
        self
    }
}

impl egui::Widget for RingedButton<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let tokens = ThemeTokens::from_ui(ui);
        let response = ui.add(self.button);
        let (rect, ink) = match self.ring {
            Ring::OnAccent => (
                response.rect.shrink(metrics::FOCUS_STROKE_PX),
                tokens.on_accent(),
            ),
            Ring::Around => (
                response.rect.expand(metrics::FOCUS_STROKE_PX),
                tokens.accent(),
            ),
        };
        paint_focus_ring(ui.painter(), &response, rect, metrics::RADIUS_CELL_PX, ink);
        response
    }
}

/// Toggle triangle of a collapsing header in the theme ink, with the focus ring. egui's own
/// triangle takes the ink meant for an accent fill and vanishes on a panel when focused.
pub fn paint_disclosure_icon(ui: &mut egui::Ui, openness: f32, response: &egui::Response) {
    let tokens = ThemeTokens::from_ui(ui);
    let rect = egui::Rect::from_center_size(
        response.rect.center(),
        response.rect.size() * DISCLOSURE_ICON_SCALE,
    );
    let rotation = egui::emath::Rot2::from_angle(egui::remap(
        openness,
        0.0..=1.0,
        -std::f32::consts::FRAC_PI_2..=0.0,
    ));
    let points = [rect.left_top(), rect.right_top(), rect.center_bottom()]
        .map(|point| rect.center() + rotation * (point - rect.center()))
        .to_vec();
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        tokens.text(),
        egui::Stroke::NONE,
    ));
    paint_focus_ring(
        ui.painter(),
        response,
        response.rect.expand(metrics::FOCUS_STROKE_PX),
        metrics::RADIUS_CELL_PX,
        tokens.accent(),
    );
}
